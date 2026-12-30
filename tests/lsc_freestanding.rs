//! `lsc build --target aarch64-none`: a
//! freestanding Linux arm64 `Image` built from a
//! `pub fn osMain(deviceTree: int) -> int`, through the `lsc` binary
//! (`lsc_test_compiler::path()`), so that these tests check what users run
//! and outlive the Rust lsc, whose tests/freestanding_image.rs called its
//! library. They check the header without QEMU, the refusals, and real
//! boots under `qemu-system-aarch64` at EL1 and at EL2, with the heap, the
//! budgets and `print` (`LSC_SKIP_QEMU=1` skips the boots, with a line;
//! `LSC_QEMU_BOOT_LOG=<file>` adds one line per boot to <file>, which
//! a release run counts).
//!
//! Each check here is one of tests/freestanding_image.rs's, by the same
//! name where it is the same check. Every user-visible
//! check of that file is here or in tests/lsc_arch_check.rs; the rest read
//! the Rust lsc's LLVM IR, clang's code or frames, or the boot stub alone,
//! and end with it.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const OS_MAIN_RETURNS_7: &str = "pub fn osMain(deviceTree: int) -> int:\n  return 7\n";

fn dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("lsc-freestanding");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What `lsc build --target aarch64-none` takes besides the source.
#[derive(Default, Clone, Copy)]
struct Flags {
    /// `--dev`, which `print` needs: a build is a prod build otherwise.
    dev: bool,
    /// `--memory <bytes>`.
    memory: Option<u64>,
    /// `--stack <bytes>`.
    stack: Option<u64>,
    /// `--reached-only`, which lowers only what the program reaches
    /// (compiler/lsc/reach.lsc), as a plain build now does by default.
    reached: bool,
    /// `--all-functions`, which lowers every function, as every build did
    /// before the cut became a native build's default: only where a test
    /// compares the two forms. Neither flag is the plain build, what a
    /// bare-metal `lsc build` ships.
    whole: bool,
    /// `--checked-bounds`: each proved index, sum and divisor checked
    /// again at run time, which a bare-metal build takes only as given.
    checked: bool,
}

const DEV: Flags =
    Flags { dev: true, memory: None, stack: None, reached: false, whole: false, checked: false };

/// Builds `source` for `--target aarch64-none` into `<dir>/<name>`; returns
/// the Image's path, or what `lsc` printed on standard error where it
/// failed.
fn try_build(name: &str, source: &str, flags: Flags) -> Result<PathBuf, String> {
    let source_path = dir().join(format!("{name}.lsc"));
    std::fs::write(&source_path, source).unwrap();
    let image = dir().join(name);
    let mut command = Command::new(lsc_test_compiler::path());
    // `LSC_FRONT_DOOR=off` takes lsc past its front door, so it builds the
    // image in this process and a stand-aside keeps lsc's own line and
    // status (compiler/lsc/front.lsc, `frontDoor`).
    command.env("LSC_FRONT_DOOR", "off");
    command.args(["build", "--target", "aarch64-none"]);
    if flags.dev {
        command.arg("--dev");
    }
    if let Some(bytes) = flags.memory {
        command.arg("--memory").arg(bytes.to_string());
    }
    if let Some(bytes) = flags.stack {
        command.arg("--stack").arg(bytes.to_string());
    }
    if flags.reached {
        command.arg("--reached-only");
    }
    if flags.whole {
        command.arg("--all-functions");
    }
    if flags.checked {
        command.arg("--checked-bounds");
    }
    let output = command.arg(&source_path).arg("-o").arg(&image).output().unwrap();
    if output.status.success() {
        Ok(image)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn build(name: &str, source: &str, flags: Flags) -> PathBuf {
    try_build(name, source, flags).unwrap_or_else(|stderr| panic!("`lsc build` of {name} failed:\n{stderr}"))
}

fn build_image(name: &str, source: &str) -> Vec<u8> {
    std::fs::read(build(name, source, Flags::default())).unwrap()
}

/// The first line of what `lsc build` printed for `source`, which must fail.
fn refusal(name: &str, source: &str) -> String {
    let stderr = try_build(name, source, Flags::default()).expect_err("the build must be refused");
    stderr.lines().next().unwrap_or("").to_string()
}

/// What `lsc build` printed for `source`, which must fail: its error line
/// without the source's path, `<line>:<column>: error: <message>`, then
/// each help line under it.
fn refused_at(name: &str, source: &str) -> String {
    let stderr = try_build(name, source, Flags::default()).expect_err("the build must be refused");
    let mut lines = stderr.lines().skip_while(|line| !line.contains(": error: "));
    let error = lines.next().unwrap_or_else(|| panic!("{name}: no error line in:\n{stderr}"));
    let placed = error.split_once(".lsc:").map_or(error, |(_, rest)| rest);
    let mut kept = vec![placed.to_string()];
    kept.extend(lines.take_while(|line| line.starts_with("  help: ")).map(str::to_string));
    kept.join("\n")
}

fn u32le(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn u64le(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn the_image_header_is_exact() {
    let image = build_image("header", OS_MAIN_RETURNS_7);
    assert!(image.len() >= 64, "an Image is at least a 64-byte header");

    // code0: a `b` instruction (bits 31:26 = 0b000101) whose PC-relative
    // target lies inside the file.
    let code0 = u32le(&image, 0);
    assert_eq!(code0 & 0xfc00_0000, 0x1400_0000, "code0 must be a `b` instruction");
    let imm26 = (code0 & 0x03ff_ffff) as i32;
    let signed = (imm26 << 6) >> 6;
    let target = signed as i64 * 4;
    assert!(target >= 0 && (target as usize) < image.len(), "code0's target must lie inside the file");

    assert_eq!(u32le(&image, 4), 0, "code1 must be 0");
    assert_eq!(u64le(&image, 8), 0, "text_offset must be 0");

    // The file stops before .bss, which holds the 64 KiB boot stack and the
    // 4 KiB translation table; image_size must cover both.
    let image_size = u64le(&image, 16);
    assert!(
        image_size >= image.len() as u64 + 64 * 1024 + 4096,
        "image_size must cover the file, the boot stack and the table"
    );
    assert_eq!(image_size % 4096, 0, "image_size must be a multiple of 4 KiB");

    assert_eq!(u64le(&image, 24), 0x2, "flags must be 0x2");
    assert_eq!(u64le(&image, 32), 0, "res2 must be 0");
    assert_eq!(u64le(&image, 40), 0, "res3 must be 0");
    assert_eq!(u64le(&image, 48), 0, "res4 must be 0");
    assert_eq!(u32le(&image, 56), 0x644d_5241, "magic must be 'ARM\\x64'");
    assert_eq!(u32le(&image, 60), 0, "res5 must be 0");
}

#[test]
fn the_image_carries_the_exit_line_prefix() {
    let image = build_image("exit-prefix", OS_MAIN_RETURNS_7);
    assert!(contains(&image, b"bare-metal: exit "), "the Image must contain the exact exit-line prefix");
}

/// A follow-up: lsc scans each Image's code, its own and the
/// runtime units', not the boot stub's, for what only a hosted program runs
/// (compiler/lsc/bare_scan.lsc): `svc`, `hvc` and `smc`, TPIDR_EL0 and
/// FP/SIMD. Every build in this suite passes it; lsc's `--plant-trap`
/// adds a function that holds one of each kind, and the build is refused
/// with the function's name, where a planted `brk` builds. The scan's unit
/// tests (bare_scan.test.lsc) cover `hvc`, `smc` and each encoding.
#[test]
fn the_image_scan_refuses_svc_tpidr_el0_and_fp() {
    build("scan-clean", OS_MAIN_RETURNS_7, Flags::default());
    assert_eq!(lsc_planted("scan-brk", OS_MAIN_RETURNS_7, "brk"), None, "a planted `brk` builds");
    for (kind, what) in [
        ("svc", "`svc #0`, a system call, where bare metal has no OS"),
        ("tpidr-el0", "a read of TPIDR_EL0, a hosted thread's pointer, where bare metal's is TPIDR_EL1"),
        ("fp", "an FP/SIMD instruction, where the FP unit is off"),
    ] {
        let stderr = lsc_planted(&format!("scan-{kind}"), OS_MAIN_RETURNS_7, kind)
            .unwrap_or_else(|| panic!("--plant-trap {kind}: the build must be refused"));
        let expected = format!(
            "aarch64-none: lsc made code that bare metal cannot run: {what}, in `lsc.own.plant.{kind}` at code offset "
        );
        assert!(stderr.contains(&expected), "--plant-trap {kind}: expected {expected:?} in:\n{stderr}");
    }
}

#[test]
fn a_program_without_os_main_is_refused() {
    let line = refusal("no-os-main", "fn helper() -> int:\n  return 1\n");
    assert!(
        line.ends_with("aarch64-none needs `pub fn osMain(deviceTree: int) -> int`"),
        "unexpected refusal: {line}"
    );
}

#[test]
fn os_main_must_be_pub() {
    let line = refusal("private-os-main", "fn osMain(deviceTree: int) -> int:\n  return 1\n");
    assert!(line.ends_with("`osMain` must be `pub`"), "unexpected refusal: {line}");
}

#[test]
fn os_main_of_another_shape_is_refused() {
    let shape = "`osMain` must read `pub fn osMain(deviceTree: int) -> int`, with no type parameters and no capability but `log`, `task`, `arch` and `cpu`";
    for (name, source) in [
        ("os-main-no-parameter", "pub fn osMain() -> int:\n  return 1\n"),
        ("os-main-string", "pub fn osMain(deviceTree: str) -> int:\n  return 1\n"),
        ("os-main-fs", "pub fn osMain[fs](deviceTree: int) -> int:\n  return 1\n"),
    ] {
        let line = refusal(name, source);
        assert!(line.ends_with(shape), "{name}: unexpected refusal: {line}");
    }
}

#[test]
fn only_build_takes_the_freestanding_target() {
    let source = dir().join("only-build.lsc");
    std::fs::write(&source, OS_MAIN_RETURNS_7).unwrap();
    for command in ["check", "run"] {
        let output = Command::new(lsc_test_compiler::path())
            .args([command, "--target", "aarch64-none"])
            .arg(&source)
            .output()
            .unwrap();
        assert!(!output.status.success(), "`lsc {command} --target aarch64-none` must fail");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(&format!("`--target aarch64-none` works only with `build`, not `{command}`")),
            "unexpected stderr for `{command}`: {stderr}"
        );
    }
}

/// `true` if the QEMU boot tests should run. They run by default, and a
/// missing `qemu-system-aarch64` fails them: a silent skip would report
/// `ok` for a test that booted nothing. `LSC_SKIP_QEMU=1` skips them on
/// purpose, with a line on stdout.
fn qemu_wanted() -> bool {
    if std::env::var("LSC_SKIP_QEMU").as_deref() == Ok("1") {
        println!("skipped: LSC_SKIP_QEMU=1");
        return false;
    }
    let installed =
        Command::new("qemu-system-aarch64").arg("--version").output().is_ok_and(|o| o.status.success());
    assert!(installed, "qemu-system-aarch64 is not installed; install it, or set LSC_SKIP_QEMU=1 to skip");
    true
}

/// One line for a QEMU boot of `image` on `machine`, appended to the file
/// `LSC_QEMU_BOOT_LOG` names, when it is set.
fn note_qemu_boot(image: &Path, machine: &str) {
    if let Some(log) = std::env::var_os("LSC_QEMU_BOOT_LOG") {
        note_qemu_boot_in(Path::new(&log), image, machine);
    }
}

/// `note_qemu_boot`'s append: one whole line in one write to a file opened
/// for appending, so lines from parallel tests never mix.
fn note_qemu_boot_in(log: &Path, image: &Path, machine: &str) {
    use std::io::Write;
    let line = format!("{} {machine}\n", image.display());
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .unwrap_or_else(|e| panic!("LSC_QEMU_BOOT_LOG {}: {e}", log.display()));
    file.write_all(line.as_bytes()).unwrap_or_else(|e| panic!("LSC_QEMU_BOOT_LOG {}: {e}", log.display()));
}

/// Runs `qemu-system-aarch64` on `image` with `cores` CPUs, killed after
/// `timeout`; returns its standard output and error (the PL011 console) and
/// whether it exited in time.
fn run_qemu(image: &Path, machine: &str, cores: u32, timeout: Duration) -> (String, bool) {
    run_qemu_with(image, machine, cores, timeout, &[])
}

/// `run_qemu`, with `extra` arguments for QEMU, such as a `loader` device.
fn run_qemu_with(
    image: &Path,
    machine: &str,
    cores: u32,
    timeout: Duration,
    extra: &[String],
) -> (String, bool) {
    let mut command = Command::new("qemu-system-aarch64");
    command.args(["-M", machine, "-cpu", "cortex-a72"]);
    if cores > 1 {
        command.arg("-smp").arg(cores.to_string());
    }
    command
        .args(extra)
        .args(["-m", "256M", "-nographic", "-no-reboot", "-nic", "none", "-kernel"])
        .arg(image)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("qemu-system-aarch64 must start");
    note_qemu_boot(image, machine);
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        out.read_to_end(&mut buf).ok();
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        err.read_to_end(&mut buf).ok();
        buf
    });
    let deadline = Instant::now() + timeout;
    let exited = loop {
        match child.try_wait() {
            Ok(Some(_)) => break true,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            _ => break false,
        }
    };
    if !exited {
        child.kill().ok();
        child.wait().ok();
    }
    let mut combined = String::from_utf8_lossy(&out_thread.join().unwrap()).into_owned();
    combined.push_str(&String::from_utf8_lossy(&err_thread.join().unwrap()));
    (combined, exited)
}

fn boot_image(image: &Path, machine: &str) -> String {
    let (output, exited) = run_qemu(image, machine, 1, Duration::from_secs(20));
    assert!(exited, "qemu-system-aarch64 did not exit within 20s; output so far:\n{output}");
    output
}

#[test]
fn boots_under_qemu() {
    let image = build("boot", OS_MAIN_RETURNS_7, Flags::default());
    if !qemu_wanted() {
        return;
    }
    // QEMU `virt` with no EL2 enters at EL1.
    let output = boot_image(&image, "virt");
    assert!(output.contains("bare-metal: exit 7"), "unexpected QEMU output:\n{output}");
}

#[test]
fn boots_from_el2_under_qemu() {
    // `virtualization=on` enters at EL2, so the stub drops to EL1 and powers
    // off over SMC; `gic-version=3` makes it enable the GICv3 system
    // registers first. The negative code checks the sign in the exit line.
    let source =
        "fn code() -> int:\n  return -42\n\npub fn osMain(deviceTree: int) -> int:\n  return code()\n";
    let image = build("boot-el2", source, Flags::default());
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt,virtualization=on,gic-version=3");
    assert!(output.contains("bare-metal: exit -42"), "unexpected QEMU output:\n{output}");
}

/// With `LSC_QEMU_BOOT_LOG` set, each QEMU boot adds one line to the file
/// it names, and a release run counts the lines, so a
/// run whose boots were all skipped is never a PASS. The append is checked
/// without QEMU; then this test runs itself again in a child process, with
/// the variable naming a fresh file and `LSC_QEMU_BOOT_LOG_CHILD` set, and
/// the child boots one image twice: the file must hold exactly two lines.
/// The child's image has a name no other test uses, so the parent's tests
/// never race it.
#[test]
fn the_qemu_boot_log_gets_one_line_per_boot() {
    const CHILD: &str = "LSC_QEMU_BOOT_LOG_CHILD";
    let machines = ["virt", "virt,virtualization=on,gic-version=3"];
    if std::env::var_os(CHILD).is_some() {
        let image = build("boot-log", OS_MAIN_RETURNS_7, Flags::default());
        for machine in machines {
            let output = boot_image(&image, machine);
            assert!(output.contains("bare-metal: exit 7"), "unexpected QEMU output on {machine}:\n{output}");
        }
        return;
    }
    let direct = dir().join("boot-log-direct.txt");
    std::fs::write(&direct, "").unwrap();
    for machine in machines {
        note_qemu_boot_in(&direct, Path::new("/images/boot"), machine);
    }
    assert_eq!(
        std::fs::read_to_string(&direct).unwrap(),
        "/images/boot virt\n/images/boot virt,virtualization=on,gic-version=3\n"
    );
    if !qemu_wanted() {
        return;
    }
    let log = dir().join("boot-log.txt");
    std::fs::write(&log, "").unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["the_qemu_boot_log_gets_one_line_per_boot", "--exact", "--test-threads", "1"])
        .env(CHILD, "1")
        .env("LSC_QEMU_BOOT_LOG", &log)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "the child failed:\n{stdout}{stderr}");
    assert!(stdout.contains("test result: ok. 1 passed;"), "the child ran no test:\n{stdout}");
    let text = std::fs::read_to_string(&log).unwrap();
    let image = dir().join("boot-log");
    let want: Vec<String> = machines.iter().map(|m| format!("{} {m}", image.display())).collect();
    assert_eq!(text.lines().collect::<Vec<_>>(), want, "one line per boot:\n{text}");
}

#[test]
fn print_shows_hello_before_exit() {
    let source = "pub fn osMain[log](deviceTree: int) -> int:\n  print(\"hello\")\n  return 0\n";
    let image = build("print-hello", source, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    let hello_at = output.find("hello").expect("the output must contain \"hello\"");
    let exit_at = output.find("bare-metal: exit 0").expect("the output must contain the exit line");
    assert!(hello_at < exit_at, "\"hello\" must print before the exit line:\n{output}");
}

#[test]
fn heap_types_build_a_value_from_a_list_a_map_and_a_struct() {
    let source = "struct Counts:\n  total: int\n\npub fn osMain[log](deviceTree: int) -> int:\n  mut items: List<str> = []\n  let i = 0\n  while i < 1000:\n    now items.push(i.text())\n    now i = i + 1\n  mut m = Map<int, int>()\n  now i = 0\n  while i < 1000:\n    now m[i] = i\n    now i = i + 1\n  c = Counts(total: items.length())\n  print(c.total.add(m.length(), saturate).text())\n  return 0\n";
    let image = build("heap-types", source, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(output.contains("2000\nbare-metal: exit 0"), "unexpected QEMU output:\n{output}");
}

/// QEMU zeroes its RAM and real hardware need not, and the region holds what
/// was there before: every page that
/// runtime/freestanding.lsc's `lsc_sys_mmap` hands out must read as zeros,
/// as mmap(2)'s do, since lsc's heap reads a fresh table as empty. This
/// fills 64 MiB of the region, from 0x4100_0000, with 0xa5 before the boot
/// (a QEMU `loader` device), over the stack arena's top and the heap's
/// first chunks; the image (at 0x4020_0000) and QEMU's device tree (at
/// 0x4800_0000 with 256 MiB) stay clear of it.
#[test]
fn mapped_pages_read_as_zeros_whatever_the_ram_held() {
    let source = format!(
        "{SQUARE}pub fn osMain[log, task](deviceTree: int) -> int:\n  mut items: List<str> = []\n  let i = 0\n  while i < 1000:\n    now items.push(i.text())\n    now i = i + 1\n  mut m = Map<int, int>()\n  now i = 0\n  while i < 1000:\n    now m[i] = i\n    now i = i + 1\n  a = task square(6)\n  b = task square(7)\n  x <= a\n  y <= b\n  print(items.length().add(m.length(), saturate).text())\n  print(x.add(y, saturate).text())\n  return 0\n"
    );
    let image = build("dirty-ram", &source, DEV);
    if !qemu_wanted() {
        return;
    }
    let junk = dir().join("dirty-ram.bin");
    let size = 64 << 20;
    if std::fs::metadata(&junk).map(|m| m.len()).unwrap_or(0) != size {
        std::fs::write(&junk, vec![0xa5u8; size as usize]).unwrap();
    }
    let loader = format!("loader,file={},addr=0x41000000,force-raw=on", junk.display());
    let (output, exited) =
        run_qemu_with(&image, "virt", 1, Duration::from_secs(20), &["-device".to_string(), loader]);
    assert!(exited, "qemu-system-aarch64 did not exit within 20s; output so far:\n{output}");
    assert!(output.contains("2000\n85\nbare-metal: exit 0"), "unexpected QEMU output:\n{output}");
}

/// A block of 64 MiB or more that lsc's heap frees goes back through
/// `lsc_sys_munmap`, which must keep a range below the top for reuse, not
/// lose it. Each round maps a 70 MB buffer
/// above the one it then frees: about 140 MB live at most, where losing
/// each freed one would need 560 MB of the 256 MiB.
#[test]
fn freed_large_blocks_are_mapped_again() {
    let source = "pub fn osMain[log](deviceTree: int) -> int:\n  let keep = Bytes.withCapacity(70000000)\n  let i = 0\n  while i < 8:\n    next = Bytes.withCapacity(70000000)\n    now keep = next\n    now i = i + 1\n  print(i.add(keep.length(), saturate).text())\n  return 0\n";
    boots_to("large-churn", source, DEV, "8\nbare-metal: exit 0");
}

#[test]
fn exceeding_memory_panics_with_the_budget_message() {
    let source = "pub fn osMain[log](deviceTree: int) -> int:\n  mut items: List<str> = []\n  let i = 0\n  while i < 100000:\n    now items.push(i.text())\n    now i = i + 1\n  print(items.length().text())\n  return 0\n";
    let image = build("memory-exceeded", source, Flags { memory: Some(65536), ..DEV });
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(
        output.contains("bare-metal: panic memory budget exhausted\nbare-metal: exit 101"),
        "unexpected QEMU output:\n{output}"
    );
}

#[test]
fn a_refused_try_with_capacity_gives_null_under_qemu() {
    let source = "pub fn osMain[log](deviceTree: int) -> int:\n  big = Bytes.tryWithCapacity(1000000)\n  \
                  print(if big is null: \"refused\" else: \"made\")\n  \
                  mut small = Bytes.tryWithCapacity(16) ?: Bytes.withCapacity(0)\n  \
                  now small.push(9)\n  print(small.hex())\n  return 0\n";
    let image = build("try-with-capacity", source, Flags { memory: Some(65536), ..DEV });
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(output.contains("refused\n09\nbare-metal: exit 0"), "unexpected QEMU output:\n{output}");
}

#[test]
fn set_bytes_copies_a_range_under_qemu() {
    let source = "pub fn osMain[log](deviceTree: int) -> int:\n  \
                  mut b = Bytes.fromHex(\"0102030405\") ?: Bytes.withCapacity(0)\n  \
                  src = Bytes.fromHex(\"aabbcc\") ?: Bytes.withCapacity(0)\n  \
                  copy = b\n  inside = now b.setBytes(1, src, 1, 3)\n  \
                  over = now b.setBytes(4, src)\n  \
                  print(f'${inside} ${over} ${b.hex()} ${copy.hex()}')\n  \
                  now b.setBytes(1, b, 0, 4)\n  print(b.hex())\n  return 0\n";
    let image = build("set-bytes", source, Flags { memory: Some(65536), ..DEV });
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(
        output.contains("true false 01bbcc0405 0102030405\n0101bbcc04\nbare-metal: exit 0"),
        "unexpected QEMU output:\n{output}"
    );
}

const DEEP_RECURSION: &str = "fn depth(n: int) -> int:\n  if n <= 0:\n    return 0\n  return depth(n.sub(1, saturate)).add(1, saturate)\n\npub fn osMain[log](deviceTree: int) -> int:\n  print(depth(100000).text())\n  return 0\n";

/// `osMain` runs as the scheduler's root task, on segments linked from the
/// stack arena, which the default 16 MiB `--stack` sizes; the 64 KiB boot
/// stack cannot hold this recursion.
#[test]
fn os_main_runs_as_a_task_with_deep_recursion() {
    let image = build("deep-recursion", DEEP_RECURSION, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(output.contains("100000\nbare-metal: exit 0"), "unexpected QEMU output:\n{output}");
}

/// The stack budget bounds the stack arena: 64 KiB cannot hold the
/// recursion, and the panic names the stack's budget, not the heap's.
#[test]
fn the_stack_budget_is_reported_when_exhausted() {
    let image = build("deep-recursion-small-stack", DEEP_RECURSION, Flags { stack: Some(65536), ..DEV });
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(
        output.contains("bare-metal: panic stack budget exhausted\nbare-metal: exit 101")
            && !output.contains("100000"),
        "unexpected QEMU output:\n{output}"
    );
}

/// `build --target aarch64-none` takes `--stack` in lsc's size syntax.
#[test]
fn build_takes_a_stack_budget() {
    let source = dir().join("stack-budget.lsc");
    std::fs::write(&source, OS_MAIN_RETURNS_7).unwrap();
    let image = dir().join("stack-budget-image");
    let output = Command::new(lsc_test_compiler::path())
        .args(["build", "--target", "aarch64-none", "--stack", "1_mib"])
        .arg(&source)
        .arg("-o")
        .arg(&image)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let image = std::fs::read(&image).unwrap();
    assert_eq!(u32le(&image, 56), 0x644d_5241, "magic must be 'ARM\\x64'");
}

/// `build --target aarch64-none` as a shell runs it, with no `LSC_OBJCOPY`
/// and without the loader path `cargo test` sets. The Rust lsc's link
/// fell back to `rustc`'s `rust-objcopy`, which once failed to load its
/// `libLLVM` from a shell; lsc writes the Image itself.
#[test]
fn build_links_an_image_without_cargo_on_the_loader_path() {
    let source = dir().join("loader-path.lsc");
    std::fs::write(&source, OS_MAIN_RETURNS_7).unwrap();
    let image = dir().join("loader-path-image");
    let output = Command::new(lsc_test_compiler::path())
        .args(["build", "--target", "aarch64-none"])
        .arg(&source)
        .arg("-o")
        .arg(&image)
        .env_remove("LSC_OBJCOPY")
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("DYLD_LIBRARY_PATH")
        .env_remove("DYLD_FALLBACK_LIBRARY_PATH")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let image = std::fs::read(&image).unwrap();
    assert_eq!(u32le(&image, 56), 0x644d_5241, "magic must be 'ARM\\x64'");
}

const SQUARE: &str = "fn square(n: int) -> int:\n  return n.mul(n, saturate)\n\n";

/// Builds `source` with `flags` and boots it on QEMU `virt`; the console
/// must hold `want`.
fn boots_to(name: &str, source: &str, flags: Flags, want: &str) {
    let image = build(name, source, flags);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(output.contains(want), "{name}: unexpected QEMU output:\n{output}");
}

#[test]
fn tasks_spawn_and_wait() {
    let source = format!(
        "{SQUARE}pub fn osMain[log, task](deviceTree: int) -> int:\n  a = task square(6)\n  b = task square(7)\n  x <= a\n  y <= b\n  print(x.add(y, saturate).text())\n  return 0\n"
    );
    boots_to("tasks-spawn-and-wait", &source, DEV, "85\nbare-metal: exit 0");
}

/// 1,000 tasks, one at a time, in a 1 MiB stack arena: it holds them only
/// if each task's blocks return to it.
#[test]
fn a_thousand_tasks_reuse_the_stack_arena() {
    let source = format!(
        "{SQUARE}pub fn osMain[log, task](deviceTree: int) -> int:\n  let sum = 0\n  let i = 0\n  while i < 1000:\n    h = task square(i)\n    v <= h\n    now sum = sum.add(v, saturate)\n    now i = i + 1\n  print(sum.text())\n  return 0\n"
    );
    boots_to(
        "a-thousand-tasks",
        &source,
        Flags { stack: Some(1048576), ..DEV },
        "332833500\nbare-metal: exit 0",
    );
}

#[test]
fn channel_ping_pong() {
    let source = "fn pong[task](inbox: Channel<int>, outbox: Channel<int>):\n  while v <:= inbox.receive():\n    _ <= outbox.send(v.add(1, saturate))\n  now outbox.close()\n\npub fn osMain[log, task](deviceTree: int) -> int:\n  inbox = Channel<int>(capacity: 1)\n  outbox = Channel<int>(capacity: 1)\n  p = task pong(inbox, outbox)\n  let sum = 0\n  let v = 0\n  while v < 1000:\n    _ <= inbox.send(v)\n    if reply <:= outbox.receive():\n      now sum = sum.add(reply, saturate)\n    now v = v + 1\n  now inbox.close()\n  <= p\n  print(sum.text())\n  return 0\n";
    boots_to("channel-ping-pong", source, DEV, "500500\nbare-metal: exit 0");
}

/// Nothing outside the tasks can wake a waiting task on this target, so
/// the scheduler panics instead of waiting forever.
#[test]
fn every_task_waiting_panics_with_deadlock() {
    let source = "pub fn osMain[log, task](deviceTree: int) -> int:\n  ch = Channel<int>(capacity: 1)\n  v <= ch.receive()\n  return 0\n";
    boots_to(
        "every-task-waiting",
        source,
        Flags::default(),
        "bare-metal: panic deadlock: every task is waiting\nbare-metal: exit 101",
    );
}

#[test]
fn a_generator_sums_in_a_for_loop() {
    let source = "fn upTo(n: int) -> Seq<int>:\n  let i = 0\n  while i < n:\n    yield i\n    now i = i + 1\n\npub fn osMain[log](deviceTree: int) -> int:\n  let sum = 0\n  for x in upTo(10):\n    now sum = sum.add(x, saturate)\n  print(sum.text())\n  return 0\n";
    boots_to("a-generator-sums", source, DEV, "45\nbare-metal: exit 0");
}

#[test]
fn a_closure_boots() {
    let source = "pub fn osMain(deviceTree: int) -> int:\n  double = x => x * 2\n  return double(21)\n";
    boots_to("a-closure-boots", source, Flags::default(), "bare-metal: exit 42");
}

#[test]
fn parallel_map_spawns_tasks() {
    let source = "pub fn osMain[log, task](deviceTree: int) -> int:\n  squares = [1, 2, 3].parallelMap(x => x.mul(x, saturate))\n  let sum = 0\n  for s in squares:\n    now sum = sum.add(s, saturate)\n  print(sum.text())\n  return 0\n";
    boots_to("parallel-map-spawns-tasks", source, DEV, "14\nbare-metal: exit 0");
}

/// A value of a float type would compile to an FP instruction, which
/// traps: the stub never turns the FP unit on.
#[test]
fn floating_point_is_refused_with_its_real_reason() {
    let line = refusal("float", "pub fn osMain(deviceTree: int) -> int:\n  x: float64 = 1.0\n  return 0\n");
    assert!(
        line.ends_with(
            "aarch64-none: floating point needs `CPACR_EL1.FPEN`, FP registers in the context frame, and FP state in 2c's exception frame"
        ),
        "unexpected refusal: {line}"
    );
}

#[test]
fn a_disallowed_capability_on_a_plain_function_is_refused_as_needing_an_os_driver_or_device() {
    let source =
        "fn helper[net]() -> int:\n  return 1\n\npub fn osMain[log](deviceTree: int) -> int:\n  return 0\n";
    let line = refusal("net-helper", source);
    assert!(
        line.ends_with("aarch64-none: the `net` capability needs an OS, a driver, or a device"),
        "unexpected refusal: {line}"
    );
}

/// An optional capability bare metal has none of (`[net?]`) is no use
/// while nothing grants it, as the hosted check reads it now, so
/// the build goes on; the required `[net]` above is still refused.
#[test]
fn an_optional_capability_bare_metal_lacks_builds() {
    let source = "fn helper[net?]() -> int:\n  return 1\n\npub fn osMain[log](deviceTree: int) -> int:\n  return helper()\n";
    build("net-optional-helper", source, Flags::default());
}

/// A body that uses an optional capability bare metal has none of does so
/// behind a check (`if net != null:`), whose branch would still call what
/// bare metal lacks, so the build is refused at that check, on line 2, with
/// the required item's message.
#[test]
fn an_optional_capability_bare_metal_lacks_is_refused_at_its_check() {
    let source = format!(
        "fn dial[net?]() -> int:\n  if net != null:\n    _ <= net.connect(\"example.com\", Port(80))\n    return 1\n  return 0\n\n{OS_MAIN_RETURNS_0}"
    );
    let got = refused_at("net-optional-used", &source);
    assert!(
        got.starts_with("2:")
            && got
                .ends_with(": error: aarch64-none: the `net` capability needs an OS, a driver, or a device"),
        "unexpected refusal: {got}"
    );
}

/// `uuid.v4` holds `random`, and the build drops it (`bareLive`), so a
/// function that lists `random?` and calls it behind `if random != null:`
/// is refused at that check, as is one that draws with `random.int`.
#[test]
fn a_call_behind_a_check_of_random_is_refused_at_the_check() {
    let message = ": error: aarch64-none: the `random` capability needs an OS, a driver, or a device";
    for (name, call) in
        [("uuid-v4-optional", "_ <= uuid.v4()"), ("random-int-optional", "_ <= random.int(0, 10)")]
    {
        let source = format!(
            "fn id[random?]() -> int:\n  if random != null:\n    {call}\n    return 1\n  return 0\n\n{OS_MAIN_RETURNS_0}"
        );
        let got = refused_at(name, &source);
        assert!(got.starts_with("2:") && got.ends_with(message), "{name}: unexpected refusal: {got}");
    }
}

// The rest of the Rust lsc's freestanding refusals (src/check/freestanding.rs,
// `refuse`), which lsc makes in compiler/lsc/bare_check.lsc, in their
// order and with their messages. Each case compares the whole error line
// with its place, as both compilers print it.

/// `osMain` returning 0, after a program's own items.
const OS_MAIN_RETURNS_0: &str = "pub fn osMain(deviceTree: int) -> int:\n  return 0\n";

/// An `osMain` that names a library namespace, `hash`, so the build links
/// its hidden module, as a build of more than one module does.
const OS_MAIN_HASHES: &str =
    "pub fn osMain(deviceTree: int) -> int:\n  return hash.sha256(\"a\".bytes()).finish().length()\n";

/// Checks each `(name, source, want)`, where `want` is what [refused_at]
/// must give, and reports every case that differs at once.
fn expect_refusals(cases: &[(&str, String, &str)]) {
    let mut wrong = Vec::new();
    for (name, source, want) in cases {
        let got = refused_at(name, source);
        if got != *want {
            wrong.push(format!("{name}:\n  want: {want:?}\n  got:  {got:?}\n{source}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} cases differ:\n\n{}", wrong.len(), cases.len(), wrong.join("\n\n"));
}

/// Its `/` and `%` would need compiler-rt, which the Rust lsc's link does
/// not carry; the message names that reason, not a phase.
#[test]
fn a_128_bit_integer_is_refused_by_name() {
    expect_refusals(&[(
        "int128",
        "pub fn osMain(deviceTree: int) -> int:\n  x: int128 = 10\n  return 0\n".to_string(),
        "2:15: error: aarch64-none: 128-bit integers need compiler-rt, which the freestanding link does not carry",
    )]);
}

/// An interface is refused with the Rust lsc's reason: its freestanding
/// module had no code to emit a vtable frame's type.
#[test]
fn interfaces_are_refused_with_their_real_reason() {
    expect_refusals(&[(
        "interface",
        format!(
            "interface Named:\n  name: str\n  fn describe(self) -> str\nstruct Dog impl Named:\n  name: str\n  fn describe(self) -> str: self.name\nfn greet(value: Named) -> str:\n  return value.describe()\n\n{OS_MAIN_RETURNS_0}"
        ),
        "7:1: error: aarch64-none: interfaces need vtable frame types, which `finish_freestanding` has no code to emit",
    )]);
}

/// A generic function is refused at its declaration, whose signature holds
/// its type parameter.
#[test]
fn generic_functions_are_refused_with_their_real_reason() {
    expect_refusals(&[(
        "generic",
        format!("fn identity<T>(value: T) -> T:\n  return value\n\n{OS_MAIN_RETURNS_0}"),
        "1:1: error: aarch64-none: generic functions need each call's substituted signature checked; aarch64-none checks the unsubstituted declaration instead",
    )]);
}

/// A type that needs an OS, a driver or a device (here `Stream`) is refused
/// with that reason, before the function's capability.
#[test]
fn streams_are_refused_as_needing_an_os_driver_or_device() {
    expect_refusals(&[(
        "stream",
        format!("fn readFrame[net](s: Stream) -> int:\n  return 0\n\n{OS_MAIN_RETURNS_0}"),
        "1:1: error: aarch64-none: streams need an OS, a driver, or a device",
    )]);
}

/// The message of the floating-point refusal.
const FLOAT_REFUSED: &str = "error: aarch64-none: floating point needs `CPACR_EL1.FPEN`, FP registers in the context frame, and FP state in 2c's exception frame";

/// The check walks a generator's body and a closure's body, so floating
/// point is refused there too, on line 2 of each program.
#[test]
fn floating_point_inside_a_generator_or_a_closure_is_still_refused() {
    expect_refusals(&[
        (
            "float-in-generator",
            "fn values() -> Seq<int>:\n  if 1.5 > 1.0:\n    yield 1\n\npub fn osMain(deviceTree: int) -> int:\n  let n = 0\n  for x in values():\n    now n = n.add(1, saturate)\n  return n\n".to_string(),
            &format!("2:6: {FLOAT_REFUSED}"),
        ),
        (
            "float-in-closure",
            "pub fn osMain(deviceTree: int) -> int:\n  f = () => 1.5 > 1.0\n  if f():\n    return 1\n  return 0\n".to_string(),
            &format!("2:13: {FLOAT_REFUSED}"),
        ),
    ]);
}

/// The signature check looks inside `Seq<T>` and `Iterator<T>`, so a
/// refused item type is refused at the signature, on line 1.
#[test]
fn a_refused_item_type_in_a_generator_signature_is_refused_at_the_signature() {
    expect_refusals(&[
        (
            "float-seq-result",
            format!("fn values() -> Seq<float64>:\n  yield 1.5\n\n{OS_MAIN_RETURNS_0}"),
            &format!("1:1: {FLOAT_REFUSED}"),
        ),
        (
            "float-iterator-parameter",
            format!("fn skip(items: Iterator<float64>) -> int:\n  return 0\n\n{OS_MAIN_RETURNS_0}"),
            &format!("1:1: {FLOAT_REFUSED}"),
        ),
    ]);
}

/// A float inside a `yield` value itself is refused there, on line 2.
#[test]
fn a_float_inside_a_yield_value_is_refused() {
    expect_refusals(&[(
        "float-in-yield",
        "fn values() -> Seq<bool>:\n  yield 1.5 > 1.0\n\npub fn osMain(deviceTree: int) -> int:\n  let seen = false\n  for v in values():\n    now seen = v\n  if seen:\n    return 1\n  return 0\n".to_string(),
        &format!("2:9: {FLOAT_REFUSED}"),
    )]);
}

/// A closure whose parameter type comes from its place (`parallelMap` on a
/// `List<float64>`) is refused even where the body never reads it: a
/// closure's type holds its parameters' types. `xs` is a typed empty list,
/// so nothing but the closure's own type can be refused.
#[test]
fn an_unused_float_closure_parameter_is_refused() {
    expect_refusals(&[(
        "float-closure-parameter",
        "fn apply[task](xs: List<float64>) -> int:\n  return xs.parallelMap(x => 1).length()\n\npub fn osMain[log, task](deviceTree: int) -> int:\n  return 0\n".to_string(),
        &format!("2:25: {FLOAT_REFUSED}"),
    )]);
}

/// The check walks a service's fields and methods, so floating point is
/// refused there too, at its own line: a field's value on line 2, and a
/// method's body on line 5.
#[test]
fn floating_point_inside_a_service_is_still_refused() {
    let main =
        "\npub fn osMain[log, task](deviceTree: int) -> int:\n  m = Meter()\n  n <= m.get()\n  return n\n";
    expect_refusals(&[
        (
            "float-service-field",
            format!("service Meter:\n  let level = 1.5\n\n  fn get() -> int:\n    1\n{main}"),
            &format!("2:7: {FLOAT_REFUSED}"),
        ),
        (
            "float-service-method",
            format!(
                "service Meter:\n  let level: int = 0\n\n  fn get() -> int:\n    if 1.5 > 1.0: now level = 1\n    level\n{main}"
            ),
            &format!("5:8: {FLOAT_REFUSED}"),
        ),
    ]);
}

/// A struct literal that leaves out a field whose default is a float takes
/// a copy of the default, so the float is refused at the literal, as the
/// Rust lsc refuses it, though no float is written in `osMain`. Comparing
/// two such values would compare floats. Each case is built once alone,
/// and once with a library namespace, which takes the build through the
/// path that links modules.
#[test]
fn a_float_default_in_a_struct_literal_is_refused() {
    let program = |extra: &str| {
        format!(
            "struct Sample:\n  value: float64 = 1.5\n\npub fn osMain(deviceTree: int) -> int:\n  a = Sample()\n  b = Sample()\n  if a == b:\n    return {extra}\n  return 0\n"
        )
    };
    let refused = format!("5:7: {FLOAT_REFUSED}");
    expect_refusals(&[
        ("float-default", program("1"), &refused),
        ("float-default-linked", program("hash.sha256(\"a\".bytes()).finish().length()"), &refused),
    ]);
}

/// `uuid.v4` holds `random`, so a function that calls it holds `random`
/// too, and is refused at its own line, never at the hidden module's.
#[test]
fn a_function_that_calls_uuid_v4_is_refused_at_its_own_line() {
    expect_refusals(&[(
        "uuid-v4",
        format!("fn id[random]() -> str | IoError:\n  uuid.v4().await\n\n{OS_MAIN_RETURNS_0}"),
        "1:1: error: aarch64-none: the `random` capability needs an OS, a driver, or a device",
    )]);
}

/// Every other refusal of src/check/freestanding.rs and src/check/keychain.rs,
/// at its place: each type this build has no runtime for, in a signature or
/// a value; `gpu fn`; `select`; `env.platform` and `env.machine`; the
/// keychain, listed or called, with its help; a call of the `crypto` or
/// `ed25519` namespaces; and a call that passes capabilities. Then the
/// order: the keychain before a service's fields, those before any
/// function, and in a function its signature, then its capabilities, then
/// its body.
#[test]
fn every_refusal_names_its_feature_at_its_place() {
    let typed = |name: &'static str, ty: &str, feature: &'static str| {
        (name, format!("fn hold(value: {ty}) -> int:\n  return 0\n\n{OS_MAIN_RETURNS_0}"), feature)
    };
    let signatures = [
        typed("process", "Process", "1:1: error: aarch64-none: processes need an OS, a driver, or a device"),
        typed(
            "listener",
            "Listener",
            "1:1: error: aarch64-none: network listeners need an OS, a driver, or a device",
        ),
        typed("watch", "Watch", "1:1: error: aarch64-none: file watches need an OS, a driver, or a device"),
        typed("ticker", "Ticker", "1:1: error: aarch64-none: tickers need an OS, a driver, or a device"),
        typed(
            "semaphore",
            "Semaphore",
            "1:1: error: aarch64-none: semaphores need an OS, a driver, or a device",
        ),
        typed(
            "file-lock",
            "FileLock",
            "1:1: error: aarch64-none: file locks need an OS, a driver, or a device",
        ),
        typed("cleanup", "Cleanup", "1:1: error: aarch64-none: cleanups need an OS, a driver, or a device"),
        typed(
            "file-handle",
            "FileHandle",
            "1:1: error: aarch64-none: file handles need an OS, a driver, or a device",
        ),
        typed(
            "gpu-buffer",
            "GpuBuffer<int32>",
            "1:1: error: aarch64-none: the GPU needs an OS, a driver, or a device",
        ),
        typed("camera", "Camera", "1:1: error: aarch64-none: the camera needs an OS, a driver, or a device"),
        typed(
            "ed25519-key",
            "Ed25519Key",
            "1:1: error: aarch64-none: Ed25519 needs the `ed25519` runtime unit, which the freestanding link does not carry",
        ),
    ];
    let service_float = format!("5:7: {FLOAT_REFUSED}");
    let first_float = format!("2:7: {FLOAT_REFUSED}");
    let mut cases: Vec<(&str, String, &str)> = signatures.into_iter().collect();
    let more: Vec<(&str, String, &str)> = vec![
        (
            "hasher",
            format!("struct Pin impl Key:\n  n: int\n  fn hash(self, mut into: Hasher):\n    pass\n  fn equals(self, other: Pin) -> bool:\n    self.n == other.n\n\n{OS_MAIN_RETURNS_0}"),
            "3:3: error: aarch64-none: hashers need an OS, a driver, or a device",
        ),
        (
            "gpu-fn",
            format!("gpu fn twice(i: uint32) -> uint32:\n  i.mul(2, wrap)\n\n{OS_MAIN_RETURNS_0}"),
            "1:5: error: aarch64-none: the GPU needs an OS, a driver, or a device",
        ),
        (
            "camera-capability",
            format!("fn look[camera]() -> int:\n  return 0\n\n{OS_MAIN_RETURNS_0}"),
            "1:1: error: aarch64-none: the `camera` capability needs an OS, a driver, or a device",
        ),
        // A library namespace takes these two through the build that links
        // modules, which skips the hosted camera refusal on bare metal too.
        (
            "camera-capability-linked",
            format!("fn look[camera]() -> int:\n  return 0\n\n{OS_MAIN_HASHES}"),
            "1:1: error: aarch64-none: the `camera` capability needs an OS, a driver, or a device",
        ),
        (
            "camera-linked",
            format!("fn hold(value: Camera) -> int:\n  return 0\n\n{OS_MAIN_HASHES}"),
            "1:1: error: aarch64-none: the camera needs an OS, a driver, or a device",
        ),
        (
            "select",
            "pub fn osMain[task](deviceTree: int) -> int:\n  ch = Channel<int>(capacity: 1)\n  let got = 0\n  select:\n    v <= ch.receive():\n      now got = 1\n    else:\n      now got = 2\n  return got\n".to_string(),
            "4:3: error: aarch64-none: `select` waits on a clock, and this build has none",
        ),
        (
            "env-platform",
            "pub fn osMain(deviceTree: int) -> int:\n  if env.platform == \"linux\":\n    return 1\n  return 0\n".to_string(),
            "2:9: error: aarch64-none: `env.platform` names a hosted program's OS and CPU, and this build runs on no OS",
        ),
        (
            "env-machine",
            "pub fn osMain(deviceTree: int) -> int:\n  if env.machine == \"arm64\":\n    return 1\n  return 0\n".to_string(),
            "2:9: error: aarch64-none: `env.machine` names a hosted program's OS and CPU, and this build runs on no OS",
        ),
        (
            "keychain-listed",
            format!("fn load[keychain]() -> int:\n  return 0\n\n{OS_MAIN_RETURNS_0}"),
            "1:1: error: aarch64-none: `keychain` needs native macOS, and this build runs on no OS\n  help: no other target has a keychain, and none pretends to (C7): build this program natively on macOS, or keep the secret another way on this target, such as in an environment variable or a file of mode 0o600; a program that names `keychain` builds only for macOS (`lsc doc keychain`)",
        ),
        (
            "keychain-called",
            format!("fn load[keychain](account: str) -> Bytes | null | IoError:\n  secret <= keychain.get(\"clip\", account)\n  return secret\n\n{OS_MAIN_RETURNS_0}"),
            "2:21: error: aarch64-none: `keychain` needs native macOS, and this build runs on no OS\n  help: no other target has a keychain, and none pretends to (C7): build this program natively on macOS, or keep the secret another way on this target, such as in an environment variable or a file of mode 0o600; a program that names `keychain` builds only for macOS (`lsc doc keychain`)",
        ),
        (
            "crypto",
            "pub fn osMain(deviceTree: int) -> int:\n  key = crypto.x25519PublicKey(Bytes.withCapacity(32))\n  if key is Bytes:\n    return key.length()\n  return 0\n".to_string(),
            "2:15: error: aarch64-none: `crypto` needs the `crypto` runtime unit, which the freestanding link does not carry",
        ),
        (
            "ed25519",
            "pub fn osMain(deviceTree: int) -> int:\n  ok = ed25519.verify(Bytes.withCapacity(32), Bytes.withCapacity(0), Bytes.withCapacity(64))\n  if ok:\n    return 1\n  return 0\n".to_string(),
            "2:15: error: aarch64-none: Ed25519 needs the `ed25519` runtime unit, which the freestanding link does not carry",
        ),
        (
            "capabilities-passed",
            "fn helper[log]() -> int:\n  return 1\n\npub fn osMain[log](deviceTree: int) -> int:\n  return helper[log]()\n".to_string(),
            "5:10: error: aarch64-none: capabilities need an OS, a driver, or a device",
        ),
        (
            "keychain-before-service",
            "service Meter:\n  let level = 1.5\n\n  fn get() -> int:\n    1\n\nfn load[keychain]() -> int:\n  return 0\n\npub fn osMain(deviceTree: int) -> int:\n  return 0\n".to_string(),
            "7:1: error: aarch64-none: `keychain` needs native macOS, and this build runs on no OS\n  help: no other target has a keychain, and none pretends to (C7): build this program natively on macOS, or keep the secret another way on this target, such as in an environment variable or a file of mode 0o600; a program that names `keychain` builds only for macOS (`lsc doc keychain`)",
        ),
        (
            "service-before-function",
            "fn early[net]() -> int:\n  return 0\n\nservice Meter:\n  let level = 1.5\n\n  fn get() -> int:\n    1\n\npub fn osMain(deviceTree: int) -> int:\n  return 0\n".to_string(),
            &service_float,
        ),
        (
            "signature-before-capability",
            format!("fn both[net](s: Stream) -> int:\n  return 0\n\n{OS_MAIN_RETURNS_0}"),
            "1:1: error: aarch64-none: streams need an OS, a driver, or a device",
        ),
        (
            "capability-before-body",
            format!("fn both[net]() -> int:\n  x = 1.5\n  return 0\n\n{OS_MAIN_RETURNS_0}"),
            "1:1: error: aarch64-none: the `net` capability needs an OS, a driver, or a device",
        ),
        (
            "function-order",
            format!("fn first() -> int:\n  x = 1.5\n  return 0\n\nfn second[net]() -> int:\n  return 0\n\n{OS_MAIN_RETURNS_0}"),
            &first_float,
        ),
    ];
    cases.extend(more);
    expect_refusals(&cases);
}

/// A bare-metal program writes console lines with `log.out`, which the Rust
/// lsc's freestanding link could not reach: here it writes to the
/// UART through print's unit, in a prod build, with no `print`.
#[test]
fn log_out_writes_to_the_console() {
    let source = "pub fn osMain[log](deviceTree: int) -> int:\n  log(\"booted\")\n  log(42)\n  return 3\n";
    boots_to("log-out", source, Flags::default(), "booted\n42\nbare-metal: exit 3");
}

// The `arch` capability, the `[irq]` handlers and the cores, from
// tests/freestanding_image.rs (M1 phase 2c to M4), by the same names. Its
// checks of LLVM IR, clang's code and the ELF's symbols end with the Rust
// lsc; where one made a promise that a program can see, the test here boots
// a program that looks for it, or reads the Image's header, and says so.
// tests/lsc_arch_check.rs has the checker's refusals of `arch` operations.

/// `osMain`'s shape, as its refusal names it.
const OS_MAIN_SHAPE: &str = "`osMain` must read `pub fn osMain(deviceTree: int) -> int`, with no type parameters and no capability but `log`, `task`, `arch` and `cpu`";

/// A hosted build's refusal of `arch`, `{}` standing for the target.
const ARCH_ON_HOSTED: &str =
    "the `arch` capability needs `--target aarch64-none`: the {} target has no bare-metal registers";

/// QEMU `virt` with a GICv3, which the timer tests need: it defaults to a
/// GICv2.
const GIC_V3: &str = "virt,gic-version=3";

/// QEMU `virt` entered at EL2, with a GICv3.
const SMP_EL2: &str = "virt,virtualization=on,gic-version=3";

/// Where QEMU `virt` loads the Image, so the address of its byte 0
/// (`os_tables_are_zeroed_aligned_and_inside_the_image` checks that
/// `arch.image.start()` is this).
const IMAGE_START: u64 = 0x4020_0000;

/// The Image header's `image_size` (offset 16): the bytes from
/// [IMAGE_START] that the image takes, its zeroed `.bss` included.
fn image_size(image: &Path) -> u64 {
    u64le(&std::fs::read(image).unwrap(), 16)
}

/// The number after `label` on the first console line that starts with it.
fn console_value(output: &str, label: &str) -> Option<u64> {
    output.lines().find_map(|line| line.strip_prefix(label)).and_then(|rest| rest.trim().parse().ok())
}

/// [console_value], which must be there.
fn console_number(output: &str, label: &str) -> u64 {
    console_value(output, label).unwrap_or_else(|| panic!("no {label:?} line with a number in:\n{output}"))
}

/// Writes each of `files`, a path and its text, under a new folder
/// `<dir>/<name>`; returns the folder.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = dir().join(name);
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    root
}

/// In the folder `root`, `lsc check main.lsc` passes, and `lsc build` of it,
/// native and for node, is refused with `message`, whose `{}` names the
/// target.
fn refused_on_native_and_node(root: &Path, message: &str) {
    let lsc = |args: &[&str]| {
        Command::new(lsc_test_compiler::path()).current_dir(root).args(args).output().unwrap()
    };
    let check = lsc(&["check", "main.lsc"][..]);
    assert!(
        check.status.success(),
        "`lsc check` in {} must pass:\n{}",
        root.display(),
        String::from_utf8_lossy(&check.stderr)
    );
    for (target, args) in [
        ("native", &["build", "-o", "native.out", "main.lsc"][..]),
        ("node", &["build", "--target", "node", "-o", "node.mjs", "main.lsc"][..]),
    ] {
        let build = lsc(args);
        let stderr = String::from_utf8_lossy(&build.stderr);
        let wanted = message.replace("{}", target);
        assert!(
            !build.status.success() && stderr.contains(&wanted),
            "the {target} build in {} must be refused with {wanted:?}: {stderr}",
            root.display()
        );
    }
}

/// `bootBlock()`: the boot core's per-core block, the stub's `lscbare_cpu0`,
/// found in the image by the fields that the stub fills before `osMain`
/// runs (runtime/freestanding.lsc lists the layout): 64-byte aligned, with
/// `cpu_index` (40) 0, `exception_stack_top` (48) 16-byte aligned,
/// `exception_stack_limit` (56) that stack's bottom + 1 KiB, `online` (64)
/// 1 and `scheduler_stack_top` (72) the exception stack's bottom; 0 where
/// no block is. The Rust lsc's tests had its address from an LLVM hook; a
/// program has no read of `TPIDR_EL1`.
const BOOT_BLOCK: &str = "fn bootBlock[arch]() -> uint64:\n  \
    end = arch.image.end()\n  \
    let at = arch.image.start()\n  \
    while at.add(128, saturate) <= end:\n    \
      top = arch.mmio.read64(at.add(48, saturate))\n    \
      bottom = top.sub(16384, saturate)\n    \
      if top > 16384 and top.bitAnd(15) == 0 and arch.mmio.read64(at.add(40, saturate)) == 0:\n      \
        if arch.mmio.read64(at.add(64, saturate)) == 1 and arch.mmio.read64(at.add(72, saturate)) == bottom:\n        \
          if arch.mmio.read64(at.add(56, saturate)) == bottom.add(1024, saturate):\n          \
            return at\n    \
      now at = at.add(64, saturate)\n  \
    return 0\n\n";

/// `coreSlot(index, word0, word1)`: the address of `lscbare_cpus[index]`,
/// the stub's word that holds started core `index`'s block once `startCore`
/// has returned, found in the image as the first word that points past the
/// image, below the end of QEMU's 256 MiB of RAM, at a 64-byte-aligned
/// block whose `cpu_index` (40) is `index` and whose OS words (88 and 96)
/// are `word0` and `word1`; 0 where none does. The Rust lsc's tests had
/// `lscbare_cpus` from an LLVM hook.
const CORE_SLOT: &str = "fn coreSlot[arch](index: uint64, word0: uint64, word1: uint64) -> uint64:\n  \
    end = arch.image.end()\n  \
    let at = arch.image.start()\n  \
    while at.add(8, saturate) <= end:\n    \
      block = arch.mmio.read64(at)\n    \
      if block >= end and block.add(128, saturate) <= 0x5000_0000 and block.bitAnd(63) == 0:\n      \
        if arch.mmio.read64(block.add(40, saturate)) == index and arch.mmio.read64(block.add(88, saturate)) == word0:\n        \
          if arch.mmio.read64(block.add(96, saturate)) == word1:\n          \
            return at\n    \
      now at = at.add(8, saturate)\n  \
    return 0\n\n";

// IRQ, exceptions and handlers.

/// A native build and a node build refuse a program that uses `arch` or
/// declares `[irq]`, each with the message that names its target, and `lsc
/// check` of it passes. One case is a service's method.
#[test]
fn arch_and_irq_are_refused_on_native_and_node() {
    let irq = "`[irq]` needs `--target aarch64-none`: the {} target takes no interrupts";
    let service = "service S:\n  let x = 0\n\n  fn run[arch](): pass\n\nfn main(): pass\n";
    for (name, source, message) in [
        ("arch-on-hosted", "fn main[arch](): pass\n", ARCH_ON_HOSTED),
        ("irq-on-hosted", "fn f[irq](): pass\nfn main(): pass\n", irq),
        ("arch-service-on-hosted", service, ARCH_ON_HOSTED),
    ] {
        refused_on_native_and_node(&workspace(name, &[("main.lsc", source)]), message);
    }
}

/// The same refusal of `arch` in a struct's method, and in a function of an
/// imported module.
#[test]
fn arch_in_a_struct_method_or_an_imported_module_is_refused_on_native_and_node() {
    let method = workspace(
        "arch-method-on-hosted",
        &[("main.lsc", "struct Gauge:\n  x: int\n\n  fn run[arch](): pass\n\nfn main(): pass\n")],
    );
    let module = workspace(
        "arch-module-on-hosted",
        &[("main.lsc", "import armed\n\nfn main(): pass\n"), ("armed/a.lsc", "fn run[arch](): pass\n")],
    );
    for root in [method, module] {
        refused_on_native_and_node(&root, ARCH_ON_HOSTED);
    }
}

/// `osMain` may hold `log`, `task` and `arch`; `fs` gets the shape message,
/// which names them.
#[test]
fn os_main_takes_log_task_and_arch() {
    let line = refusal("os-main-takes-fs", "pub fn osMain[fs](deviceTree: int) -> int:\n  return 0\n");
    assert!(line.ends_with(OS_MAIN_SHAPE), "unexpected refusal: {line}");
    for (name, caps) in [
        ("os-main-log-task", "log, task"),
        ("os-main-log-task-arch", "log, task, arch"),
        ("os-main-arch", "arch"),
    ] {
        build(
            name,
            &format!("pub fn osMain[{caps}](deviceTree: int) -> int:\n  return 0\n"),
            Flags::default(),
        );
    }
}

/// Only the runtime grants `irq`, so an `osMain` that holds it gets the
/// shape message.
#[test]
fn os_main_cannot_hold_irq() {
    for (name, caps) in [("os-main-irq", "irq"), ("os-main-arch-irq", "arch, irq")] {
        let line = refusal(name, &format!("pub fn osMain[{caps}](deviceTree: int) -> int:\n  return 0\n"));
        assert!(line.ends_with(OS_MAIN_SHAPE), "[{caps}]: unexpected refusal: {line}");
    }
}

/// A handler that is not `pub`, lacks `irq`, takes an `int` or returns a
/// value gets its shape message. Each right shape builds, with or without
/// `arch`.
#[test]
fn handler_shapes_are_checked() {
    let on_irq = "`onIrq` must read `pub fn onIrq[irq](frame: uint64)`, and may also hold `arch`";
    let on_sync = "`onSync` must read `pub fn onSync[irq](frame: uint64, esr: uint64, elr: uint64, far: uint64)`, and may also hold `arch`";
    let on_serror = "`onSError` must read `pub fn onSError[irq](frame: uint64, esr: uint64, elr: uint64, far: uint64)`, and may also hold `arch`";
    let refused = [
        ("handler-not-pub", "fn onIrq[irq](frame: uint64): pass\n", on_irq),
        ("handler-no-irq", "pub fn onIrq(frame: uint64): pass\n", on_irq),
        ("handler-int", "pub fn onIrq[irq](frame: int): pass\n", on_irq),
        ("handler-result", "pub fn onIrq[irq](frame: uint64) -> uint64: frame\n", on_irq),
        ("handler-sync-one", "pub fn onSync[irq](frame: uint64): pass\n", on_sync),
        (
            "handler-serror-int",
            "pub fn onSError[irq](frame: uint64, esr: uint64, elr: uint64, far: int): pass\n",
            on_serror,
        ),
    ];
    for (name, handler, expected) in refused {
        let source = format!("{handler}\n{OS_MAIN_RETURNS_7}");
        let line = refusal(name, &source);
        assert!(line.ends_with(expected), "unexpected refusal: {line}\n{source}");
    }
    let built = "pub fn onIrq[irq, arch](frame: uint64): pass\n\n\
        pub fn onSync[irq](frame: uint64, esr: uint64, elr: uint64, far: uint64): pass\n\n\
        pub fn onSError[arch, irq](frame: uint64, esr: uint64, elr: uint64, far: uint64): pass\n\n";
    build("handler-shapes", &format!("{built}{OS_MAIN_RETURNS_7}"), Flags::default());
}

/// `--reached-only` keeps `osMain` and each `[irq]` handler, which only the
/// boot stub calls: before, the cut dropped them and the
/// build failed with "lsc found no label for a function". Each handler
/// writes 0xC0FFEE, whose `movz w.., #0xffee` must be in the image each
/// way: `--reached-only`, `--all-functions` and the plain build, which
/// cuts by default; the cut images boot
/// as the whole one does.
#[test]
fn reached_only_keeps_os_main_and_each_handler() {
    let handlers = [
        ("onIrq", "pub fn onIrq[irq, arch](frame: uint64)"),
        ("onSync", "pub fn onSync[irq, arch](frame: uint64, esr: uint64, elr: uint64, far: uint64)"),
        ("onSError", "pub fn onSError[irq, arch](frame: uint64, esr: uint64, elr: uint64, far: uint64)"),
        ("osCore", "pub fn osCore[irq, arch](index: uint64, word0: uint64, word1: uint64)"),
    ];
    let movz_ffee = |image: &[u8]| {
        (0..image.len().saturating_sub(3)).step_by(4).any(|at| u32le(image, at) & 0x7fff_ffe0 == 0x529f_fdc0)
    };
    for (name, head) in handlers {
        let source = format!("{head}:\n  arch.sysreg.writeIccEoir1El1(12648430)\n\n{OS_MAIN_RETURNS_7}");
        for (form, reached, whole) in [("whole", false, true), ("cut", true, false), ("plain", false, false)]
        {
            let label = format!("reached-{name}-{form}");
            let image = build(&label, &source, Flags { reached, whole, ..Flags::default() });
            assert!(
                movz_ffee(&std::fs::read(&image).unwrap()),
                "{label}: no `movz #0xffee` of the handler in the image"
            );
            if !whole && name == "onIrq" && qemu_wanted() {
                let output = boot_image(&image, "virt");
                assert!(output.contains("bare-metal: exit 7"), "{label}: unexpected QEMU output:\n{output}");
            }
        }
    }
}

/// Builds `source` with lsc's own command line, `lsc --plant-trap <kind>
/// --target arm64-none`, into `<dir>/<name>`: `--plant-trap` is a switch of
/// lsc's own build, for tests only (compiler/lsc/no_traps.lsc,
/// `plantKinds`), which `lsc build` does not take. Returns what it printed
/// on standard error where the build failed, else `None`.
fn lsc_planted(name: &str, source: &str, kind: &str) -> Option<String> {
    let source_path = dir().join(format!("{name}.lsc"));
    std::fs::write(&source_path, source).unwrap();
    let output = Command::new(lsc_test_compiler::path())
        .env("LSC_FRONT_DOOR", "off")
        .args(["--dev", "--plant-trap", kind, "--target", "arm64-none"])
        .arg(&source_path)
        .arg("-o")
        .arg(dir().join(name))
        .output()
        .unwrap();
    (!output.status.success()).then(|| String::from_utf8_lossy(&output.stderr).into_owned())
}

/// A follow-up: lsc's walk of what `[irq]` code reaches
/// (compiler/lsc/bare.lsc, `bareIrqCheck`) reads every op the arm64 target
/// turns into a call, as the Rust lsc's walk of the final IR saw every
/// call, so it fails closed. The checker refuses `print` in `[irq]` code,
/// so no source lowers to such an op there; lsc's `--plant-trap irq-print`
/// and `irq-syscall` put a `PrintInt` and a system call in a real build's
/// `onIrq`, after the checker and before the walk, and the build is
/// refused with the path. The bare.lsc unit tests (bare.test.lsc) cover
/// each op.
#[test]
fn the_irq_walk_refuses_a_print_or_a_system_call_that_lowering_adds() {
    let source = format!("pub fn onIrq[irq](frame: uint64):\n  pass\n\n{OS_MAIN_RETURNS_7}");
    build("irq-walk-clean", &source, Flags::default());
    for (kind, reached) in [
        (
            "irq-print",
            "a `PrintInt` op, which calls lsc's print helpers and the boot stub's `lscbare_console_write`",
        ),
        ("irq-syscall", "`lsc_sys_getpid`"),
    ] {
        let stderr = lsc_planted(&format!("irq-walk-{kind}"), &source, kind)
            .unwrap_or_else(|| panic!("--plant-trap {kind}: the build must be refused"));
        let expected = format!("internal error: `[irq]` code reaches {reached} through `onIrq`");
        assert!(stderr.contains(&expected), "--plant-trap {kind}: expected {expected:?} in:\n{stderr}");
    }
}

/// `struct Wide` of 128 `uint64` fields, a kilobyte that an `[irq]`
/// function can hold in its frame without allocating, and a chain of
/// `depth` `[irq]` functions, `wide0` to `wide<depth - 1>`, each of which
/// holds one and calls the next; `onIrq` calls the first.
fn wide_chain(depth: usize) -> String {
    let fields: Vec<String> = (0..128).map(|k| format!("  f{k}: uint64\n")).collect();
    let values: Vec<String> = (0..128).map(|k| format!("f{k}: x.bitXor({k})")).collect();
    let mut source = format!("struct Wide:\n{}\n", fields.concat());
    for k in 0..depth {
        let next = if k + 1 < depth { format!("wide{}(w.f127)", k + 1) } else { "w.f127".to_string() };
        source.push_str(&format!(
            "fn wide{k}[irq](x: uint64) -> uint64:\n  w = Wide({})\n  return {next}.bitXor(w.f0)\n\n",
            values.join(", ")
        ));
    }
    source.push_str("pub fn onIrq[irq](frame: uint64):\n  if wide0(frame) == 7:\n    pass\n\n");
    source.push_str(OS_MAIN_RETURNS_7);
    source
}

/// A follow-up, as the Rust lsc's `irq_code_fits_the_exception_stack`
/// (tests/freestanding_image.rs) measured its `[irq]` code: lsc checks at
/// build time that each handler's deepest chain of frames, from its own
/// frame sizes, fits the 16 KiB exception stack less the entry's 272-byte
/// frame and the 1,024 bytes below the `[irq]` bound
/// (compiler/lsc/bare_stack.lsc). The timer program and a chain of four
/// 1 KiB frames build; a chain of 24 is refused, naming the chain. The
/// Rust lsc made no such check at build time.
#[test]
fn irq_code_fits_the_exception_stack() {
    build("irq-fits-timer", &timer_program(), DEV);
    build("irq-fits-wide-4", &wide_chain(4), Flags::default());
    let line = refusal("irq-too-deep", &wide_chain(24));
    let prefix = "aarch64-none: the `[irq]` code that `lscbare_on_irq` runs needs ";
    let at = line.find(prefix).unwrap_or_else(|| panic!("unexpected refusal: {line}"));
    let need: u64 = line[at + prefix.len()..]
        .split(' ')
        .next()
        .and_then(|bytes| bytes.parse().ok())
        .unwrap_or_else(|| panic!("no byte count in: {line}"));
    assert!(need > 15088, "the chain needs {need} bytes: {line}");
    for part in [
        "more than its 15088 bytes, the 16 KiB exception stack less the exception entry's 272-byte frame and the 1,024 bytes below its `[irq]` bound: `onIrq` (",
        ") -> `wide0` (",
        ") -> `wide23` (",
    ] {
        assert!(line.contains(part), "no {part:?} in: {line}");
    }
}

/// `lsc build --target aarch64-none main.lsc` in the folder `root`; the
/// Image's path, or what `lsc` printed on standard error where it failed.
fn try_build_workspace(root: &Path) -> Result<PathBuf, String> {
    let mut command = Command::new(lsc_test_compiler::path());
    // As [try_build]: lsc builds the image in this process.
    command.env("LSC_FRONT_DOOR", "off");
    let output = command
        .current_dir(root)
        .args(["build", "--target", "aarch64-none", "main.lsc", "-o", "image"])
        .output()
        .unwrap();
    if output.status.success() {
        Ok(root.join("image"))
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

/// `lsc build --target aarch64-none app` in `root`, after `lsc pkg lock
/// app`: a package `app` whose dependencies are packages beside it, so
/// their manifests' grants decide what each package never holds
/// (`Program.withheld`). The first error line as lsc prints it,
/// `<path>.lsc:<line>:<column>: error: <message>`; the build must fail.
fn refused_in_package(name: &str, root: &Path) -> String {
    let lsc = |args: &[&str]| {
        let mut command = Command::new(lsc_test_compiler::path());
        // As [try_build]: lsc builds the image in this process.
        command.env("LSC_FRONT_DOOR", "off").current_dir(root).args(args).output().unwrap()
    };
    let locked = lsc(&["pkg", "lock", "app"]);
    assert!(locked.status.success(), "{name}: lsc pkg lock: {}", String::from_utf8_lossy(&locked.stderr));
    let built = lsc(&["build", "--target", "aarch64-none", "app", "-o", "image"]);
    assert!(!built.status.success(), "{name}: the build must be refused");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    stderr
        .lines()
        .find(|line| line.contains(": error: "))
        .unwrap_or_else(|| panic!("{name}: no error line in:\n{stderr}"))
        .to_string()
}

/// A dependency that lists an optional capability its importer's grant
/// leaves out never holds it,
/// so its check reads absent whatever the mask says and records no bit.
/// The bare check still finds the item that check names and refuses the
/// build there, on the dependency's line 2: `net` behind `net != null`,
/// and `fs.read`, not `fs.write`, behind `fs.read != null` in a list of
/// both kinds, and the root `fs` behind `fs?.writeText(...)` in that list,
/// since the check does not record which kind the call used.
#[test]
fn a_withheld_optional_capability_is_refused_at_the_dependencys_check() {
    let app_manifest = "Package(\n  name: \"pacific/app\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: [\n    Dep(name: \"radio\", path: \"../radio\")\n  ]\n)\n";
    let main = "import radio\n\npub fn osMain(deviceTree: int) -> int:\n  x <= radio.dial()\n  return x\n";
    let cases = [
        (
            "withheld-net",
            "net?",
            "pub fn dial[net?]() -> int:\n  if net != null:\n    _ <= net.connect(\"example.com\", Port(80))\n    return 1\n  return 0\n",
            "net",
        ),
        (
            "withheld-fs-read",
            "fs.read?, fs.write?",
            "pub fn dial[fs.read?, fs.write?]() -> int:\n  if fs.read != null:\n    return 1\n  return 0\n",
            "fs.read",
        ),
        (
            "withheld-fs-call",
            "fs.read?, fs.write?",
            "pub fn dial[fs.read?, fs.write?]() -> int:\n  _ <= fs?.writeText(\"/tmp/x\", \"x\")\n  return 0\n",
            "fs",
        ),
    ];
    for (name, capabilities, radio, item) in cases {
        let radio_manifest = format!(
            "Package(\n  name: \"pacific/radio\"\n  version: \"0.1.0\"\n  capabilities: [{capabilities}]\n)\n"
        );
        let root = workspace(
            name,
            &[
                ("app/package.lsc", app_manifest),
                ("app/main.lsc", main),
                ("radio/package.lsc", radio_manifest.as_str()),
                ("radio/radio.lsc", radio),
            ],
        );
        let line = refused_in_package(name, &root);
        let want =
            format!(": error: aarch64-none: the `{item}` capability needs an OS, a driver, or a device");
        assert!(
            line.contains("radio/radio.lsc:2:") && line.ends_with(&want),
            "{name}: unexpected refusal: {line}"
        );
    }
}

/// A follow-up: the handlers are the root module's own functions,
/// as the Rust lsc finds them by their linked names
/// (src/check/freestanding.rs, `handler_shapes`; src/codegen.rs,
/// `irq::HANDLERS`), never by a bare name in another module
/// (compiler/lsc/bare.lsc, `bareRootNode`). An imported module's `onIrq`,
/// of the wrong shape or the right one, is a plain function: the build
/// takes it, and the boot stub's IRQ path still calls its own weak
/// `lscbare_on_irq` ([on_irq_offset]), as with no `onIrq` at all. The
/// root's `onIrq` beside it replaces the weak default.
#[test]
fn an_on_irq_in_an_imported_module_is_no_handler() {
    let weak = on_irq_offset(&build_image("module-irq-none", OS_MAIN_RETURNS_7));
    let main = "import drivers\n\npub fn osMain(deviceTree: int) -> int:\n  return drivers.seven()\n";
    let root_irq = format!("pub fn onIrq[irq](frame: uint64):\n  pass\n\n{main}");
    let seven = "pub fn seven() -> int:\n  return 7\n\n";
    let cases = [
        (
            "module-irq-wrong-shape",
            main.to_string(),
            format!("{seven}pub fn onIrq(frame: int):\n  pass\n"),
            true,
        ),
        (
            "module-irq-right-shape",
            main.to_string(),
            format!("{seven}pub fn onIrq[irq](frame: uint64):\n  pass\n"),
            true,
        ),
        ("module-irq-and-root", root_irq, format!("{seven}pub fn onIrq(frame: int):\n  pass\n"), false),
    ];
    for (name, main_source, module, stub_default) in cases {
        let root = workspace(name, &[("main.lsc", main_source.as_str()), ("drivers/d.lsc", module.as_str())]);
        let image =
            try_build_workspace(&root).unwrap_or_else(|stderr| panic!("{name}: the build failed:\n{stderr}"));
        let called = on_irq_offset(&std::fs::read(&image).unwrap());
        assert_eq!(
            called == weak,
            stub_default,
            "{name}: the IRQ path calls {called:#x}; the stub's weak lscbare_on_irq is at {weak:#x}"
        );
    }
}

/// An address past the boot stub's 39-bit identity map: a read of it is a
/// level 0 translation fault under the stub's own table.
const UNMAPPED: &str = "0x80_0000_0000";

/// What `FAR_EL1` reads after a fault on [UNMAPPED].
const UNMAPPED_FAR: &str = "FAR=0x0000008000000000";

/// `osMain` that installs the runtime's vector table, then reads [UNMAPPED].
fn faulting_os_main() -> String {
    format!(
        "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         arch.sysreg.writeVbarEl1(arch.vectors.table())\n  \
         print(\"installed\")\n  \
         value = arch.mmio.read64({UNMAPPED})\n  \
         print(value.text())\n  \
         return 0\n"
    )
}

/// With the runtime's vectors installed, a data abort in task code reaches
/// `onSync`, which reports it with `arch.panicRegs`. ESR's low byte, 0x04,
/// is a level 0 translation fault.
#[test]
fn on_sync_prints_the_fault() {
    let source = format!(
        "pub fn onSync[irq, arch](frame: uint64, esr: uint64, elr: uint64, far: uint64):\n  \
         arch.panicRegs(\"exception ESR={{}} ELR={{}} FAR={{}}\", esr, elr, far)\n\n{}",
        faulting_os_main()
    );
    let image = build("on-sync-fault", &source, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    for expected in ["installed\nbare-metal: panic exception ESR=0x", "04 ELR=0x", UNMAPPED_FAR] {
        assert!(output.contains(expected), "no {expected:?} in:\n{output}");
    }
    assert!(
        output.contains(&format!("{UNMAPPED_FAR}\nbare-metal: exit 101")),
        "unexpected QEMU output:\n{output}"
    );
}

/// `onSync` reads the same address again. A handler runs with SPSel = 1, so
/// the second fault panics as vector 4, and the handler never finishes.
#[test]
fn a_fault_inside_a_handler_panics_with_vector_4() {
    let source = format!(
        "pub fn onSync[irq, arch](frame: uint64, esr: uint64, elr: uint64, far: uint64):\n  \
         again = arch.mmio.read64({UNMAPPED})\n  \
         arch.panicRegs(\"exception ESR={{}} ELR={{}} FAR={{}} again={{}}\", esr, elr, far, again)\n\n{}",
        faulting_os_main()
    );
    let image = build("fault-in-handler", &source, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    for expected in ["installed\nbare-metal: panic vector 4 ESR=0x", "04 ELR=0x", UNMAPPED_FAR] {
        assert!(output.contains(expected), "no {expected:?} in:\n{output}");
    }
    assert!(
        output.contains(&format!("{UNMAPPED_FAR}\nbare-metal: exit 101")),
        "unexpected QEMU output:\n{output}"
    );
    assert!(!output.contains("panic exception"), "the handler must not finish:\n{output}");
}

/// With no `onSync`, the program links against the stub's weak
/// `lscbare_on_sync`, so a fault under the runtime's table panics as vector
/// 0.
#[test]
fn a_fault_with_no_on_sync_panics_with_vector_0() {
    let image = build("no-on-sync", &faulting_os_main(), DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    for expected in ["installed\nbare-metal: panic vector 0 ESR=0x", "04 ELR=0x", UNMAPPED_FAR] {
        assert!(output.contains(expected), "no {expected:?} in:\n{output}");
    }
    assert!(
        output.contains(&format!("{UNMAPPED_FAR}\nbare-metal: exit 101")),
        "unexpected QEMU output:\n{output}"
    );
}

/// `arch.panicRegs` from task code prints each value as `0x` and 16 hex
/// digits: a `uint32` zero-extended, a negative `int` sign-extended.
#[test]
fn panic_regs_from_task_code_prints_its_line() {
    let source = "pub fn osMain[arch](deviceTree: int) -> int:\n  \
        small: uint32 = 0xbeef\n  \
        arch.panicRegs(\"task {} {} {} done\", small, -1, 0x1234_5678_9abc_def0)\n";
    boots_to(
        "panic-regs-task",
        source,
        Flags::default(),
        "bare-metal: panic task 0x000000000000beef 0xffffffffffffffff 0x123456789abcdef0 done\nbare-metal: exit 101",
    );
}

/// The GIC steps of m2-boot section 2.4 item 1 on QEMU `virt` with a GICv3:
/// the distributor gets ARE and group 1; the boot core's redistributor
/// wakes; its SGI frame puts INTID 27, the virtual timer's PPI, in group 1
/// at priority 0x80 and enables it; then the CPU interface takes system
/// registers, `EOImode` 0, the lowest priority mask and group 1.
const START_GIC: &str = "fn startGic[arch]():\n  \
    gicd_ctlr: uint64 = 0x0800_0000\n  \
    gicr_waker: uint64 = 0x080a_0014\n  \
    arch.mmio.write32(gicd_ctlr, 0x12)\n  \
    let busy = arch.mmio.read32(gicd_ctlr).bitAnd(0x8000_0000)\n  \
    while busy != 0:\n    \
      now busy = arch.mmio.read32(gicd_ctlr).bitAnd(0x8000_0000)\n  \
    arch.mmio.write32(gicr_waker, 0)\n  \
    let asleep = arch.mmio.read32(gicr_waker).bitAnd(4)\n  \
    while asleep != 0:\n    \
      now asleep = arch.mmio.read32(gicr_waker).bitAnd(4)\n  \
    arch.mmio.write32(0x080b_0080, 0x0800_0000)\n  \
    arch.mmio.write32(0x080b_0418, 0x8000_0000)\n  \
    arch.mmio.write32(0x080b_0100, 0x0800_0000)\n  \
    arch.sysreg.writeIccSreEl1(1)\n  \
    arch.sysreg.writeIccCtlrEl1(0)\n  \
    arch.sysreg.writeIccPmrEl1(0xff)\n  \
    arch.sysreg.writeIccIgrpen1El1(1)\n\n";

/// The timer tests' `onIrq`: on INTID 27 it rearms the timer for 10 ms,
/// requests a task switch and ends the interrupt. 1,023 is the spurious ID;
/// any other ID panics with it in hex.
const TIMER_ON_IRQ: &str = "pub fn onIrq[irq, arch](frame: uint64):\n  \
    id = arch.sysreg.readIccIar1El1().bitAnd(0xff_ffff)\n  \
    if id == 27:\n    \
      arch.sysreg.writeCntvTvalEl0(arch.sysreg.readCntfrqEl0() / 100)\n    \
      arch.preempt.request()\n    \
      arch.sysreg.writeIccEoir1El1(id)\n  \
    elif id < 1020:\n    \
      arch.panicRegs(\"unexpected irq {}\", id)\n\n";

/// The first lines of an `osMain` that holds `arch`: install the runtime's
/// vector table, start the GIC ([START_GIC]), and arm the virtual timer for
/// 10 ms. IRQs stay masked.
const ARM_THE_TIMER: &str = "  arch.sysreg.writeVbarEl1(arch.vectors.table())\n  \
    startGic()\n  \
    arch.sysreg.writeCntvTvalEl0(arch.sysreg.readCntfrqEl0() / 100)\n  \
    arch.sysreg.writeCntvCtlEl0(1)\n";

/// A task that prints `tick`.
const TICKER: &str = "fn ticker[log]():\n  print(\"tick\")\n\n";

/// `osMain` starts [TICKER], unmasks IRQs, and spins until the handler has
/// counted 100 requests.
fn timer_program() -> String {
    format!(
        "{TICKER}{START_GIC}{TIMER_ON_IRQ}pub fn osMain[log, task, arch](deviceTree: int) -> int:\n\
         {ARM_THE_TIMER}  \
         t = task ticker()\n  \
         arch.irq.enable()\n  \
         let spins = 0\n  \
         while arch.preempt.count() < 100:\n    \
           now spins = spins.add(1, saturate)\n  \
         print(\"spun\")\n  \
         print(\"ticks ok\")\n  \
         <= t\n  \
         return 0\n"
    )
}

/// The timer's setup with no `onIrq`: the program links against the stub's
/// weak `lscbare_on_irq`, so the first tick panics as vector 1, the IRQ
/// slot of the live group. An IRQ writes neither ESR_EL1 nor FAR_EL1, so the
/// line prints ELR only.
#[test]
fn an_irq_with_no_on_irq_panics_with_vector_1() {
    let source = format!(
        "{START_GIC}pub fn osMain[log, arch](deviceTree: int) -> int:\n\
         {ARM_THE_TIMER}  \
         arch.irq.enable()\n  \
         let spins = 0\n  \
         while spins < 100000000:\n    \
           now spins = spins + 1\n  \
         print(\"no irq\")\n  \
         return 0\n"
    );
    let image = build("no-on-irq", &source, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, GIC_V3);
    assert!(output.contains("bare-metal: panic vector 1 ELR=0x"), "unexpected QEMU output:\n{output}");
    assert!(!output.contains("ESR=") && !output.contains("FAR="), "unexpected QEMU output:\n{output}");
    assert!(output.contains("bare-metal: exit 101"), "unexpected QEMU output:\n{output}");
    assert!(!output.contains("no irq"), "the tick must come before the loop ends:\n{output}");
}

/// The virtual timer's IRQ preempts a spinning task. Without the timer,
/// `ticker` would run only when `osMain` waits for it, after `spun`; `tick`
/// first shows that a tick set the preempt word and the loop head's safe
/// point yielded. 100 ticks at 10 ms are about 1 s of guest time.
#[test]
fn the_virtual_timer_preempts_a_spinning_task() {
    let image = build("virtual-timer", &timer_program(), DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, GIC_V3);
    assert!(output.contains("tick\nspun\nticks ok\nbare-metal: exit 0"), "unexpected QEMU output:\n{output}");
}

/// `--checked-bounds` leaves `[irq]` functions out: a check's failure path
/// calls `lsc.stop_line`, which no `[irq]` code may reach (compiler/lsc/
/// bare.lsc, `bareIrqCheck`), so before they were left out the build
/// failed with "internal error: `[irq]` code reaches `lsc.stop_line`". The
/// rest of the program keeps its checks, and the image boots as a plain
/// one does.
#[test]
fn checked_bounds_leave_irq_functions_out() {
    let image = build("virtual-timer-checked", &timer_program(), Flags { checked: true, ..DEV });
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, GIC_V3);
    assert!(output.contains("tick\nspun\nticks ok\nbare-metal: exit 0"), "unexpected QEMU output:\n{output}");
}

/// After three ticks, `arch.irq.disable()` holds the next one pending: the
/// count does not move over 10,000,000 iterations. `arch.irq.enable()` then
/// takes it at once.
#[test]
fn irq_disable_holds_the_tick_until_enable() {
    let source = format!(
        "{START_GIC}{TIMER_ON_IRQ}pub fn osMain[log, arch](deviceTree: int) -> int:\n\
         {ARM_THE_TIMER}  \
         arch.irq.enable()\n  \
         let spins = 0\n  \
         while arch.preempt.count() < 3:\n    \
           now spins = spins.add(1, saturate)\n  \
         arch.irq.disable()\n  \
         held = arch.preempt.count()\n  \
         let i = 0\n  \
         while i < 10000000:\n    \
           now i = i + 1\n  \
         if arch.preempt.count() == held:\n    \
           print(\"held\")\n  \
         else:\n    \
           print(\"moved\")\n  \
         arch.irq.enable()\n  \
         while arch.preempt.count() == held:\n    \
           now spins = spins.add(1, saturate)\n  \
         print(\"resumed\")\n  \
         return 0\n"
    );
    let image = build("irq-disable-holds", &source, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, GIC_V3);
    assert!(output.contains("held\nresumed\nbare-metal: exit 0"), "unexpected QEMU output:\n{output}");
}

/// Each dispatch clears the preempt word, the boot core's block's word 0,
/// whose address [BOOT_BLOCK] finds (the Rust lsc's test had it from an
/// LLVM hook):
/// 1. `osMain` starts `setter`, sets the word, and reaches a loop head. Its
///    safe point clears the word and yields, since `setter` is ready.
/// 2. `setter` sets the word as its last act: a stand-in for a tick that
///    lands while the worker loop runs between tasks.
/// 3. The worker loop dispatches `osMain` again. It resumes in that safe
///    point, leaves the loop, and reads the word before any other safe
///    point: 0 with the clear, 1 without it.
#[test]
fn each_dispatch_clears_the_preempt_word() {
    let source = format!(
        "{BOOT_BLOCK}fn setter[arch](cpu: uint64):\n  \
         arch.mmio.write64(cpu, 1)\n\n\
         pub fn osMain[log, task, arch](deviceTree: int) -> int:\n  \
         cpu = bootBlock()\n  \
         if cpu == 0:\n    \
           print(\"no boot block\")\n    \
           return 1\n  \
         t = task setter(cpu)\n  \
         arch.mmio.write64(cpu, 1)\n  \
         let i = 1\n  \
         while i < 1:\n    \
           now i = i + 1\n  \
         if arch.mmio.read64(cpu) == 0:\n    \
           print(\"cleared\")\n  \
         else:\n    \
           print(\"still set\")\n  \
         <= t\n  \
         return 0\n"
    );
    boots_to("dispatch-clears-preempt", &source, DEV, "cleared\nbare-metal: exit 0");
}

/// An `[irq]` function's prologue reads its bound from the core's block,
/// `exception_stack_limit` (56). `osMain` sets the boot core's to its
/// `exception_stack_top` (48), above every `sp` on the exception stack,
/// through [BOOT_BLOCK]'s address (the Rust lsc's test did it in an LLVM
/// hook), so the first tick's `onIrq` panics with the bound's message
/// before it ends the interrupt, and the loop never ends.
/// [irq_disable_holds_the_tick_until_enable] runs the same `onIrq` under
/// the stub's own bound.
#[test]
fn block_v2_an_irq_bound_above_sp_panics_as_exhausted() {
    let source = format!(
        "{START_GIC}{TIMER_ON_IRQ}{BOOT_BLOCK}pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         cpu = bootBlock()\n  \
         if cpu == 0:\n    \
           print(\"no boot block\")\n    \
           return 1\n  \
         arch.mmio.write64(cpu.add(56, saturate), arch.mmio.read64(cpu.add(48, saturate)))\n\
         {ARM_THE_TIMER}  \
         print(\"armed\")\n  \
         arch.irq.enable()\n  \
         let spins = 0\n  \
         while spins < 100000000:\n    \
           now spins = spins + 1\n  \
         print(\"no irq\")\n  \
         return 0\n"
    );
    let image = build("block-v2-irq-bound", &source, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, GIC_V3);
    assert!(
        output.contains("armed\nbare-metal: panic exception stack exhausted\nbare-metal: exit 101"),
        "unexpected QEMU output:\n{output}"
    );
    assert!(!output.contains("no irq"), "the tick must come before the loop ends:\n{output}");
}

/// The Image's word at file offset `at`.
fn word_at(image: &[u8], at: usize) -> u32 {
    u32le(image, at)
}

/// The file offset of the function that the boot stub's IRQ path calls:
/// the `bl` of `el1t_irq` (runtime/boot-aarch64.s), the only place where
/// the frame's last `stp x0, x1, [sp, #256]` is followed by `mov x0, sp`
/// and then a `bl` (the synchronous and SError paths read ESR_EL1 between
/// them). The `bl`'s target is `lscbare_on_irq`, the program's `onIrq`
/// once the image's link replaced the stub's weak default.
fn on_irq_offset(image: &[u8]) -> usize {
    let mut found = Vec::new();
    let mut at = 0;
    while at + 12 <= image.len() {
        let bl = word_at(image, at + 8);
        if word_at(image, at) == 0xa910_07e0
            && word_at(image, at + 4) == 0x9100_03e0
            && bl & 0xfc00_0000 == 0x9400_0000
        {
            let imm26 = (bl & 0x03ff_ffff) as i32;
            let delta = ((imm26 << 6) >> 6) as i64 * 4;
            found.push((at as i64 + 8 + delta) as usize);
        }
        at += 4;
    }
    assert_eq!(found.len(), 1, "the image must have one IRQ path that calls a handler: {found:?}");
    found[0]
}

/// The Rust lsc's test 5 (docs/m1-phase-2c-arch.md, step 3) read the IR:
/// an `[irq]` function has no checked entry and does have the exception
/// stack's bound. This reads the Image instead: the stub's IRQ path calls
/// `onIrq` itself, not a checked entry, whose first instruction would be
/// `mrs x16, tpidr_el1` and whose second the load of the worker at 32
/// (target_arm64.lsc, `emitArm64StackCheck`); and `onIrq`'s first
/// instructions read TPIDR_EL1 and the core's block's word at 56, the
/// bound (target_arm64.lsc, `emitArm64ExceptionBound`). Its safe points are the
/// walk's (bare.lsc, `bareIrqCheck`): a safe point's call of
/// `lscbare_safe_point` from `[irq]` code fails the build, which
/// compiler/lsc/bare.test.lsc checks. A program without `onIrq` keeps the
/// stub's weak default, which panics with the slot's number.
#[test]
fn irq_functions_have_no_safe_point_and_no_checked_entry() {
    let source = format!(
        "{START_GIC}fn drain[irq](n: uint64) -> uint64:\n  \
         let i: uint64 = 0\n  \
         while i < n:\n    \
           now i = i + 1\n  \
         i\n\n\
         pub fn onIrq[irq, arch](frame: uint64):\n  \
         id = arch.sysreg.readIccIar1El1().bitAnd(0xff_ffff)\n  \
         if id == 27:\n    \
           arch.sysreg.writeCntvCtlEl0(0)\n    \
           arch.preempt.request()\n    \
           if drain(100000) != 100000:\n      \
             arch.panicRegs(\"drain {{}}\", id)\n    \
           arch.sysreg.writeIccEoir1El1(id)\n  \
         elif id < 1020:\n    \
           arch.panicRegs(\"unexpected irq {{}}\", id)\n\n\
         pub fn osMain[log, arch](deviceTree: int) -> int:\n\
         {ARM_THE_TIMER}  \
         arch.irq.enable()\n  \
         while arch.preempt.count() < 1:\n    \
           pass\n  \
         print(\"drained\")\n  \
         return 0\n"
    );
    let image_path = build("irq-entry", &source, DEV);
    let image = std::fs::read(&image_path).unwrap();
    let on_irq = on_irq_offset(&image);
    let first: Vec<u32> = (0..48).map(|k| word_at(&image, on_irq + 4 * k)).collect();
    assert_ne!(first[0] & 0xffff_ffe0, 0xd538_d080, "onIrq must have no checked entry: {first:08x?}");
    let mrs = first.iter().position(|&w| w & 0xffff_ffe0 == 0xd538_d080).expect("onIrq reads TPIDR_EL1");
    // `ldr xN, [xM, #56]`, or `add xK, xM, #56` before an `ldr` at offset 0.
    let at_56 = |w: u32| {
        (w & 0xffc0_0000 == 0xf940_0000 && (w >> 10) & 0xfff == 7)
            || (w & 0xffc0_0000 == 0x9100_0000 && (w >> 10) & 0xfff == 56)
    };
    assert!(
        first[mrs..mrs + 8].iter().any(|&w| at_56(w)),
        "onIrq must load the bound at [TPIDR_EL1 + 56]: {first:08x?}"
    );
    // A follow-up: the Rust lsc's test read the IR for the safe
    // point's call; this reads the Image for its load of the preempt word.
    // No safe point is in `onIrq`, nor in any function it calls, `drain`
    // among them, while `osMain`'s loop has one.
    for at in std::iter::once(on_irq).chain(bl_targets(&image, on_irq)) {
        let end = function_end(&image, at);
        assert_eq!(
            safe_points(&image, at, end),
            0,
            "a safe point in the code at {at:#x}, which onIrq reaches"
        );
    }
    assert!(safe_points(&image, 0, image.len()) > 0, "the Image must have osMain's safe point");
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image_path, GIC_V3);
    assert!(output.contains("drained\nbare-metal: exit 0"), "unexpected QEMU output:\n{output}");
}

/// `stp x29, x30, [sp, #-16]!`, the frame record's push at a function's
/// entry (target_arm64.lsc, `Enter`).
const FRAME_PUSH: u32 = 0xa9bf_7bfd;

/// Where the function whose code starts at `from` ends, near enough: at
/// the second frame record's push from `from` on, the next function's (the
/// first is its own), or the Image's end.
fn function_end(image: &[u8], from: usize) -> usize {
    let mut pushes = 0;
    let mut at = from;
    while at + 4 <= image.len() {
        if word_at(image, at) == FRAME_PUSH {
            pushes += 1;
            if pushes == 2 {
                return at;
            }
        }
        at += 4;
    }
    image.len()
}

/// The targets of the `bl`s in the function whose code starts at `from`
/// (`function_end`).
fn bl_targets(image: &[u8], from: usize) -> Vec<usize> {
    let mut targets = Vec::new();
    let end = function_end(image, from);
    let mut at = from;
    while at < end {
        let word = word_at(image, at);
        if word & 0xfc00_0000 == 0x9400_0000 {
            let delta = ((((word & 0x03ff_ffff) as i32) << 6) >> 6) as i64 * 4;
            targets.push((at as i64 + delta) as usize);
        }
        at += 4;
    }
    targets
}

/// How many of lsc's safe points the code from `from` to `end` holds, by
/// their address of the preempt word, the core's block's word 0
/// (compiler/lsc/lower_tasks.lsc, `safePoint`): `mrs x<r>, tpidr_el1`,
/// then `add x<r>, x<r>, #0` (target_arm64.lsc, `ThreadAddr`). `[irq]`
/// code reads the block only at 40 and 56, and `arch.preempt.request()`
/// stores to word 0 without that `add`.
fn safe_points(image: &[u8], from: usize, end: usize) -> usize {
    let mut found = 0;
    let mut at = from;
    while at + 8 <= end.min(image.len()) {
        let mrs = word_at(image, at);
        if mrs & 0xffff_ffe0 == 0xd538_d080 {
            let r = mrs & 31;
            if word_at(image, at + 4) == 0x9100_0000 | (r << 5) | r {
                found += 1;
            }
        }
        at += 4;
    }
    found
}

/// The file offset of the function that the boot stub's synchronous path
/// calls: in `el1t_sync` (runtime/boot-aarch64.s), the frame's last `stp
/// x0, x1, [sp, #256]`, `mov x0, sp` and three `mrs` (ESR_EL1, ELR_EL1,
/// FAR_EL1), then a `bl` that a `b` follows; `el1t_serror`'s `bl` is
/// followed by `mov x0, #3`. The `bl`'s target is `lscbare_on_sync`, the
/// program's `onSync` once the image's link replaced the stub's weak
/// default.
fn on_sync_offset(image: &[u8]) -> usize {
    let mut found = Vec::new();
    let mut at = 0;
    while at + 28 <= image.len() {
        let bl = word_at(image, at + 20);
        if word_at(image, at) == 0xa910_07e0
            && word_at(image, at + 4) == 0x9100_03e0
            && (8..20).step_by(4).all(|k| word_at(image, at + k) & 0xfff0_0000 == 0xd530_0000)
            && bl & 0xfc00_0000 == 0x9400_0000
            && word_at(image, at + 24) & 0xfc00_0000 == 0x1400_0000
        {
            let imm26 = (bl & 0x03ff_ffff) as i32;
            let delta = ((imm26 << 6) >> 6) as i64 * 4;
            found.push((at as i64 + 20 + delta) as usize);
        }
        at += 4;
    }
    assert_eq!(found.len(), 1, "the image must have one synchronous path that calls a handler: {found:?}");
    found[0]
}

/// The exception stack is 16 KiB, and its bound is its bottom + 1 KiB.
const EXCEPTION_STACK: u64 = 16384;

/// The canary that [large_frame_program]'s `osMain` writes below the
/// exception stack, from [CANARY_BELOW] to [CANARY_ABOVE] bytes below its
/// bottom: the boot stack's, whose top 4 KiB the scheduler's loop keeps.
const CANARY: u64 = 0x5afe_c0de_5afe_c0de;
const CANARY_BELOW: u64 = 61440;
const CANARY_ABOVE: u64 = 4096;

/// A program whose `onSync` takes a frame larger than the exception stack:
/// `count` values of `frame`, which a chain then adds in the reverse
/// order, so all of them are live at once. `osMain` prints the exception
/// stack's top ([BOOT_BLOCK]), writes [CANARY] over the boot stack below
/// it, installs the runtime's vectors and reads [UNMAPPED], so the fault
/// reaches `onSync`, whose prologue's bound panics before the body runs.
fn large_frame_program(count: usize) -> String {
    let mut source = String::from(BOOT_BLOCK);
    source.push_str("pub fn onSync[irq, arch](frame: uint64, esr: uint64, elr: uint64, far: uint64):\n");
    for k in 0..count {
        source.push_str(&format!("  v{k} = frame.add({k}, wrap)\n"));
    }
    source.push_str("  let sum: uint64 = esr\n");
    for k in (0..count).rev() {
        source.push_str(&format!("  now sum = sum.add(v{k}, wrap)\n"));
    }
    source.push_str("  arch.panicRegs(\"sum {} ELR={} FAR={}\", sum, elr, far)\n\n");
    source.push_str(&format!(
        "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         boot = bootBlock()\n  \
         if boot == 0:\n    \
           print(\"no boot block\")\n    \
           return 1\n  \
         top = arch.mmio.read64(boot.add(48, saturate))\n  \
         print(\"exception stack top \" + top.text())\n  \
         let at = top.sub({}, saturate)\n  \
         while at < top.sub({}, saturate):\n    \
           arch.mmio.write64(at, {CANARY:#x})\n    \
           now at = at.add(8, saturate)\n  \
         arch.sysreg.writeVbarEl1(arch.vectors.table())\n  \
         print(\"installed\")\n  \
         value = arch.mmio.read64({UNMAPPED})\n  \
         print(value.text())\n  \
         return 0\n",
        EXCEPTION_STACK + CANARY_BELOW,
        EXCEPTION_STACK + CANARY_ABOVE,
    ));
    source
}

/// How many values [large_frame_program]'s `onSync` holds: with one 8-byte
/// slot each, at least 21 KiB, so a frame taken before the bound would
/// reach more than 4 KiB below the exception stack, into [CANARY].
const LARGE_FRAME_VALUES: usize = 2800;

/// `source`, a dev build, built by lsc without its build-time check of the
/// `[irq]` stack (`--plant-trap irq-stack-unchecked`, a switch of lsc's
/// own build for tests: compiler/lsc/bare.lsc, `bareUncheckedStack`), so
/// that a handler too deep for that check builds and its prologue's bound
/// panics at run time. `lsc build` refuses the same source, naming the
/// handler; the Image's path.
fn build_with_unchecked_irq_stack(name: &str, source: &str) -> PathBuf {
    let refused = try_build(&format!("{name}-checked"), source, DEV)
        .expect_err("`lsc build` must refuse a handler too deep for the exception stack");
    assert!(
        refused.contains("aarch64-none: the `[irq]` code that `lscbare_on_sync` runs needs "),
        "unexpected refusal:\n{refused}"
    );
    if let Some(stderr) = lsc_planted(name, source, "irq-stack-unchecked") {
        panic!("lsc --plant-trap irq-stack-unchecked of {name} failed:\n{stderr}");
    }
    dir().join(name)
}

/// The former Rust lsc test
/// `a_large_irq_frame_is_allocated_before_the_bound_reads_sp`
/// (tests/freestanding_image.rs) checked that clang allocated an `[irq]`
/// function's whole frame before its bound read `sp`, so that the bound
/// covered all of it; lsc checks the bound before it takes the frame
/// (target_arm64.lsc, `emitArm64ExceptionBound`). `onSync`'s first
/// instructions, with a frame over 16 KiB ([large_frame_program]): `mov
/// x16, sp`, the frame's size into x17 (`movz` and `movk`), `subs x16, x16,
/// x17` and `b.lo`, which a size past `sp` takes; `mrs x17, tpidr_el1`, the
/// bound's `ldr x17, [x17, #56]`, `cmp x16, x17` and `b.hs`. No instruction
/// before them writes `sp`, and the first one after them that does is the
/// frame record's `stp x29, x30, [sp, #-16]!`, whose 16 bytes and the `sub
/// sp`s after it are no more than the size the bound checked. Under QEMU,
/// the fault reaches `onSync`, which panics with "exception stack
/// exhausted", and `sp` at the panic's PSCI `SYSTEM_OFF` (QMP `info
/// registers`) is still on the exception stack: the panic's own calls ran
/// there. `lsc build` refuses such a handler at build time (a follow-up,
/// compiler/lsc/bare_stack.lsc), so the test builds it with
/// that check left out ([build_with_unchecked_irq_stack]).
#[test]
fn a_large_irq_frame_is_checked_before_it_is_taken() {
    let image_path =
        build_with_unchecked_irq_stack("irq-large-frame", &large_frame_program(LARGE_FRAME_VALUES));
    let image = std::fs::read(&image_path).unwrap();
    let on_sync = on_sync_offset(&image);
    let code: Vec<u32> = (0..64).map(|k| word_at(&image, on_sync + 4 * k)).collect();
    assert_eq!(code[0], 0x9100_03f0, "onSync must start with `mov x16, sp`: {code:08x?}");
    let mut k = 1;
    let mut checked: u64 = 0;
    loop {
        let w = code[k];
        let part = u64::from((w >> 5) & 0xffff) << (16 * ((w >> 21) & 3));
        match w & 0xff80_001f {
            0xd280_0011 => checked = part,
            0xf280_0011 => checked |= part,
            _ => break,
        }
        k += 1;
    }
    assert!(k > 1, "the bound's `movz x17`: {code:08x?}");
    let bound = [0xeb11_0210, 0x5400_0003, 0xd538_d091, 0xf940_1e31, 0xeb11_021f, 0x5400_0002];
    let mask = [0xffff_ffff, 0xff00_001f, 0xffff_ffff, 0xffff_ffff, 0xffff_ffff, 0xff00_001f];
    for (j, (&want, &mask)) in bound.iter().zip(mask.iter()).enumerate() {
        assert_eq!(code[k + j] & mask, want, "the bound's instruction {j} after the size: {code:08x?}");
    }
    // `stp ..., [sp, #imm]!`, `sub sp, sp, #imm` or `mov sp, xN`.
    let writes_sp = |w: u32| {
        (w & 0xffc0_03e0 == 0xa980_03e0)
            || (w & 0xff80_03ff == 0xd100_03ff)
            || (w & 0xff80_001f == 0x9100_001f)
    };
    let first = code.iter().position(|&w| writes_sp(w)).expect("onSync's frame");
    assert!(first > k + 5, "onSync writes sp before its bound: {code:08x?}");
    assert_eq!(code[first], 0xa9bf_7bfd, "the frame record's `stp` first: {code:08x?}");
    let mut taken: u64 = 16;
    for &w in &code[first + 1..first + 5] {
        if w & 0xff80_03ff == 0xd100_03ff {
            let imm = u64::from((w >> 10) & 0xfff);
            taken += if w & (1 << 22) != 0 { imm << 12 } else { imm };
        }
    }
    println!("onSync: the bound checks {checked} bytes; the frame takes {taken}");
    assert!(taken > EXCEPTION_STACK, "onSync's frame must be over the exception stack: {taken} bytes");
    assert!(checked >= taken, "the bound checks {checked} bytes of a {taken}-byte frame");
    if !qemu_wanted() {
        return;
    }
    let console = dir().join("irq-large-frame.txt");
    let (output, replies) = smp_qemu_after_power_off(&image_path, "virt", 1, &console, |_| {
        vec![("info registers".to_string(), 0)]
    });
    println!("{output}\nQMP:\n{}", replies.join("\n"));
    assert!(
        output.contains("installed\nbare-metal: panic exception stack exhausted\nbare-metal: exit 101"),
        "unexpected QEMU output:\n{output}"
    );
    let top = console_number(&output, "exception stack top ");
    assert_eq!(replies.len(), 1, "QMP replies: {replies:?}");
    let sp = smp_sp(&replies[0]);
    assert!(
        (top - EXCEPTION_STACK..top).contains(&sp),
        "onSync panicked with sp {sp:#x}, off its exception stack below {top:#x}"
    );
}

/// A review's regression: an `[irq]` function whose frame would
/// pass the exception stack's bottom stores nothing below it. Before the
/// fix, `onSync`'s prologue took its frame and stored its parameters, and
/// the bound after that panicked with `sp` far below the bottom, so the
/// panic's own frames landed on the boot stack. `osMain` writes [CANARY]
/// below the exception stack ([large_frame_program]); after the panic and
/// its exit line, every word of it is intact (QMP `xp`).
#[test]
fn an_oversized_irq_frame_leaves_the_stack_below_intact() {
    let image =
        build_with_unchecked_irq_stack("irq-oversized-canary", &large_frame_program(LARGE_FRAME_VALUES));
    if !qemu_wanted() {
        return;
    }
    let console = dir().join("irq-oversized-canary.txt");
    let words = (CANARY_BELOW - CANARY_ABOVE) / 8;
    let (output, replies) = smp_qemu_after_power_off(&image, "virt", 1, &console, |so_far| {
        console_value(so_far, "exception stack top ")
            .map(|top| (format!("xp /{words}gx {:#x}", top - EXCEPTION_STACK - CANARY_BELOW), 0))
            .into_iter()
            .collect()
    });
    assert!(
        output.contains("installed\nbare-metal: panic exception stack exhausted\nbare-metal: exit 101"),
        "unexpected QEMU output:\n{output}"
    );
    assert_eq!(replies.len(), 1, "QMP replies: {replies:?}");
    let values: Vec<u64> = replies[0]
        .lines()
        .filter_map(|line| line.split_once(": "))
        .flat_map(|(_, values)| values.split_whitespace())
        .map(|word| u64::from_str_radix(word.trim_start_matches("0x"), 16).unwrap())
        .collect();
    assert_eq!(values.len() as u64, words, "QMP `xp` reply:\n{}", replies[0]);
    let broken: Vec<usize> = (0..values.len()).filter(|&i| values[i] != CANARY).collect();
    assert!(
        broken.is_empty(),
        "{} of the {words} words below the exception stack changed, the nearest {} bytes below its bottom",
        broken.len(),
        broken.last().map_or(0, |&i| CANARY_BELOW - 8 * i as u64)
    );
}

// Sysregs, MMU and counter.

/// `readCntfrqEl0()` is above 0, and `ICC_SRE_EL1` takes a write and reads
/// back; the bit's value is not asserted.
#[test]
fn sysregs_read_under_qemu() {
    let source = "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
        freq = arch.sysreg.readCntfrqEl0()\n  \
        if freq > 0:\n    \
          print(\"cntfrq ok\")\n  \
        arch.sysreg.writeIccSreEl1(1)\n  \
        sre = arch.sysreg.readIccSreEl1()\n  \
        print(sre.bitAnd(1).text())\n  \
        return 0\n";
    let image = build("sysregs-read", source, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, GIC_V3);
    assert!(output.contains("cntfrq ok"), "unexpected QEMU output:\n{output}");
    assert!(output.contains("bare-metal: exit 0"), "unexpected QEMU output:\n{output}");
}

/// On QEMU `virt`'s one core, `readMpidrEl1()` has bit 31 (RES1) set and
/// affinity 0.0.0, booted at EL1 and at EL2, where the stub copies
/// `MPIDR_EL1` into `VMPIDR_EL2`, which an EL1 read returns.
#[test]
fn read_mpidr_el1_under_qemu() {
    let source = "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
        mpidr = arch.sysreg.readMpidrEl1()\n  \
        if mpidr.bitAnd(0x80ff_ffff) == 0x8000_0000:\n    \
          print(\"mpidr ok\")\n  \
        return 0\n";
    let image = build("mpidr", source, DEV);
    if !qemu_wanted() {
        return;
    }
    for machine in ["virt", SMP_EL2] {
        let output = boot_image(&image, machine);
        assert!(output.contains("mpidr ok"), "unexpected QEMU output on {machine}:\n{output}");
        assert!(output.contains("bare-metal: exit 0"), "unexpected QEMU output on {machine}:\n{output}");
    }
}

/// A program that calls `readMpidrEl1` passes `lsc check`, and its native
/// and node builds are refused.
#[test]
fn read_mpidr_el1_is_refused_on_native_and_node() {
    let source = "fn affinity[arch]() -> uint64:\n  return arch.sysreg.readMpidrEl1().bitAnd(0xff_ffff)\n\n\
        fn main(): pass\n";
    refused_on_native_and_node(&workspace("mpidr-on-hosted", &[("main.lsc", source)]), ARCH_ON_HOSTED);
}

/// The same for the counter, the core's index and PSCI's two operations.
#[test]
fn cntvct_cpu_index_and_psci_are_refused_on_native_and_node() {
    let source = "fn probe[arch]() -> uint64:\n  \
        arch.psci.useSmc(false)\n  \
        t = arch.sysreg.readCntvctEl0()\n  \
        i = arch.cpu.index()\n  \
        return t.max(i).max(arch.psci.version())\n\n\
        fn main(): pass\n";
    refused_on_native_and_node(
        &workspace("cntvct-cpu-psci-on-hosted", &[("main.lsc", source)]),
        ARCH_ON_HOSTED,
    );
}

/// `osMain[arch]` polls the PL011's `FR` (bit 5, TXFF) with `read32` and
/// writes each byte of `mmio\n` to `DR` with `write32`.
#[test]
fn mmio_writes_the_pl011() {
    let source = "pub fn osMain[arch](deviceTree: int) -> int:\n  \
        fr: uint64 = 0x0900_0018\n  \
        dr: uint64 = 0x0900_0000\n  \
        for b in [109, 109, 105, 111, 10]:\n    \
          let full = arch.mmio.read32(fr).bitAnd(32)\n    \
          while full != 0:\n      \
            now full = arch.mmio.read32(fr).bitAnd(32)\n    \
          arch.mmio.write32(dr, b.to(uint32, saturate))\n  \
        return 0\n";
    boots_to("mmio-pl011", source, Flags::default(), "mmio\nbare-metal: exit 0");
}

/// `tables() % 4096 == 0`, `tablesSize() == 36864`, `image.start() ==
/// 0x4020_0000`, the tables inside the image's bounds, and all 4,608 of
/// their words read 0 (the stub zeroes them with the rest of the bss).
#[test]
fn os_tables_are_zeroed_aligned_and_inside_the_image() {
    let source = "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
        t = arch.mmu.tables()\n  \
        tableSize = arch.mmu.tablesSize()\n  \
        imageStart = arch.image.start()\n  \
        imageEnd = arch.image.end()\n  \
        let ok = t % 4096 == 0\n  \
        if tableSize != 36864:\n    \
          now ok = false\n  \
        if imageStart != 0x4020_0000:\n    \
          now ok = false\n  \
        if imageStart > t:\n    \
          now ok = false\n  \
        if t.add(tableSize, saturate) > imageEnd:\n    \
          now ok = false\n  \
        let i: uint64 = 0\n  \
        while i < 4608:\n    \
          addr = t.add(i.mul(8, saturate), saturate)\n    \
          if arch.mmio.read64(addr) != 0:\n      \
            now ok = false\n    \
          now i = i + 1\n  \
        if ok:\n    \
          print(\"ok\")\n  \
        return 0\n";
    boots_to("os-tables", source, DEV, "ok\nbare-metal: exit 0");
}

/// `osMain` writes two level-1 block entries into `tables()`, `0x0` as
/// Device-nGnRE with PXN and UXN and `0x4000_0000` as Normal write-back,
/// the stub's own `MAIR_EL1` indexes, switches to them with the stub's
/// `TCR_EL1`, prints `switched`, then reads `0x8000_0000`, which the new
/// table leaves unmapped. Under the stub's own vectors the translation
/// fault (ESR's low byte 0x05, level 1) panics by name.
#[test]
fn switch_tables_keeps_running_and_unmaps_the_rest() {
    let source = "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
        t = arch.mmu.tables()\n  \
        deviceEntry: uint64 = 0x0060_0000_0000_0701\n  \
        normalEntry: uint64 = 0x0000_0000_4000_0705\n  \
        arch.mmio.write64(t, deviceEntry)\n  \
        arch.mmio.write64(t.add(8, saturate), normalEntry)\n  \
        arch.mmu.switchTables(t, arch.sysreg.readTcrEl1())\n  \
        print(\"switched\")\n  \
        fault = arch.mmio.read64(0x8000_0000)\n  \
        return 0\n";
    let image = build("switch-tables", source, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(output.contains("switched\n"), "unexpected QEMU output:\n{output}");
    let after_switch = output.split("switched\n").nth(1).unwrap_or("");
    assert!(
        after_switch.contains("05 elr=0x") && after_switch.contains("far=0x0000000080000000"),
        "unexpected QEMU output:\n{output}"
    );
    assert!(output.contains("bare-metal: exit 101"), "unexpected QEMU output:\n{output}");
}

/// `switchTables` with `TCR_EL1`'s IRGN0 and ORGN0 (bits 11:8) cleared
/// panics before it touches anything, and `switched` never prints.
#[test]
fn switch_tables_refuses_a_tcr_without_cacheable_walks() {
    let source = "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
        t = arch.mmu.tables()\n  \
        walks: uint64 = 0xf00\n  \
        tcr = arch.sysreg.readTcrEl1().bitAnd(walks.bitNot())\n  \
        arch.mmu.switchTables(t, tcr)\n  \
        print(\"switched\")\n  \
        return 0\n";
    let image = build("switch-tables-bad-tcr", source, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(
        output.contains(
            "bare-metal: panic switchTables: tcr walks must be write-back cacheable\nbare-metal: exit 101"
        ),
        "unexpected QEMU output:\n{output}"
    );
    assert!(!output.contains("switched"), "unexpected QEMU output:\n{output}");
}

/// Once a core is started, `switchTables` panics before it touches
/// TTBR0_EL1, TCR_EL1 or the TLB, at `-smp 2`, entered at EL1 and at EL2:
/// right after `startCore`, while core 1 is most likely still coming up,
/// and once `coreOnline(1)`. The same call switched in `osTables()` before
/// the start; here `switched` never prints.
#[test]
fn switch_tables_is_refused_once_a_core_is_started() {
    let runs: Vec<(&str, PathBuf)> = [
        ("coming-up", "", ""),
        ("online", "if waitOnline(1):\n    print(\"core 1 online\")\n  ", "core 1 online\n"),
    ]
    .into_iter()
    .map(|(name, wait, online)| {
        let source = format!(
            "{SMP_PRELUDE}pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
             osTables()\n  \
             print(\"start \" + arch.smp.startCore(1, 1, 0, 0).text())\n  \
             {wait}arch.mmu.switchTables(arch.mmu.tables(), arch.sysreg.readTcrEl1())\n  \
             print(\"switched\")\n  \
             return 0\n"
        );
        (online, build(&format!("switch-tables-smp-{name}"), &source, DEV))
    })
    .collect();
    if !qemu_wanted() {
        return;
    }
    for (online, image) in &runs {
        let expected = format!(
            "start 0\n{online}bare-metal: panic switchTables: other cores are started\nbare-metal: exit 101"
        );
        for machine in [GIC_V3, SMP_EL2] {
            let (output, exited) = run_qemu(image, machine, 2, Duration::from_secs(20));
            assert!(exited, "qemu-system-aarch64 did not exit within 20s; output so far:\n{output}");
            assert!(output.contains(&expected), "{machine}: unexpected QEMU output:\n{output}");
            assert!(!output.contains("switched"), "{machine}: unexpected QEMU output:\n{output}");
        }
    }
}

/// Two counter reads with a loop between them grow, and the boot core's
/// `cpu.index()` is 0, booted at EL1 and at EL2.
#[test]
fn cntvct_and_cpu_index_under_qemu() {
    let source = "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
        first = arch.sysreg.readCntvctEl0()\n  \
        let i = 0\n  \
        while i < 10000:\n    \
          now i = i + 1\n  \
        second = arch.sysreg.readCntvctEl0()\n  \
        if second > first:\n    \
          print(\"cntvct grew\")\n  \
        print(\"cpu index\")\n  \
        print(arch.cpu.index().text())\n  \
        return 0\n";
    let image = build("cntvct", source, DEV);
    if !qemu_wanted() {
        return;
    }
    for machine in ["virt", SMP_EL2] {
        let output = boot_image(&image, machine);
        assert!(output.contains("cntvct grew"), "unexpected QEMU output on {machine}:\n{output}");
        assert!(output.contains("cpu index\n0\n"), "unexpected QEMU output on {machine}:\n{output}");
        assert!(output.contains("bare-metal: exit 0"), "unexpected QEMU output on {machine}:\n{output}");
    }
}

/// Only a call of `arch.mmu.tables()` reserves the 36,864 bytes of tables:
/// `tablesSize()` and the image's bounds do not. The Rust lsc's test read
/// the IR; here the Image header's `image_size` shows them: the same
/// program with a `tables()` call added takes at least 32 KiB more (the
/// tables less up to 4 KiB of alignment), which it could not if it already
/// held them.
#[test]
fn os_tables_are_emitted_only_for_a_program_that_calls_tables() {
    let program = |tables: &str| {
        format!(
            "pub fn osMain[arch](deviceTree: int) -> int:\n  \
             size = arch.mmu.tablesSize()\n  \
             start = arch.image.start()\n  \
             end = arch.image.end()\n  \
             {tables}return 0\n"
        )
    };
    let without = image_size(&build("os-tables-uncalled", &program(""), Flags::default()));
    let with =
        image_size(&build("os-tables-called", &program("t = arch.mmu.tables()\n  "), Flags::default()));
    assert!(with >= without + 32768, "image_size {without} without `tables()` and {with} with it");
}

/// The image holds the tables, 4 KiB-aligned, in its zeroed `.bss` (past
/// the Image file's end) and inside the header's `image_size`. The Rust
/// lsc's test read `lscbare_os_tables` from the ELF's symbol table; here
/// the program prints `tables()`.
#[test]
fn the_linked_image_names_lscbare_os_tables() {
    let source = "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
        t = arch.mmu.tables()\n  \
        print(\"tables at \" + t.text())\n  \
        return 0\n";
    let image = build("os-tables-placed", source, DEV);
    let bytes = std::fs::read(&image).unwrap();
    let (file, size) = (bytes.len() as u64, u64le(&bytes, 16));
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(output.contains("bare-metal: exit 0"), "unexpected QEMU output:\n{output}");
    let tables = console_number(&output, "tables at ");
    let offset = tables.checked_sub(IMAGE_START).unwrap_or_else(|| panic!("the tables at {tables:#x}"));
    assert_eq!(tables % 4096, 0, "the tables at {tables:#x}");
    assert!(offset >= file, "the tables at {tables:#x} are in the Image file's {file} bytes, not its .bss");
    assert!(offset + 36864 <= size, "the tables at {tables:#x} end past image_size {size:#x}");
}

// SMP, PSCI, startCore and osCore.

/// `arch.psci.version()` over the conduit that `useSmc` hands over, HVC at
/// EL1 on plain `virt` and SMC at an EL2 entry, is PSCI 0.2 or later and
/// not an error. Then `osMain` returns, and the power-off runs over the
/// same conduit, so QEMU exits.
#[test]
fn psci_version_under_qemu() {
    let runs: Vec<(&str, PathBuf)> = [("psci-el1", "false", "virt"), ("psci-el2", "true", SMP_EL2)]
        .into_iter()
        .map(|(name, smc, machine)| {
            let source = format!(
                "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
                 arch.psci.useSmc({smc})\n  \
                 version = arch.psci.version()\n  \
                 print(\"psci version\")\n  \
                 print(version.text())\n  \
                 if version >= 2 and version < 0x8000_0000:\n    \
                   print(\"psci ok\")\n  \
                 return 0\n"
            );
            (machine, build(name, &source, DEV))
        })
        .collect();
    if !qemu_wanted() {
        return;
    }
    for (machine, image) in &runs {
        let output = boot_image(image, machine);
        assert!(output.contains("psci ok"), "unexpected QEMU output on {machine}:\n{output}");
        assert!(output.contains("bare-metal: exit 0"), "unexpected QEMU output on {machine}:\n{output}");
    }
}

/// An image that hands over the conduit and then returns still powers off:
/// `useSmc(true)` at an EL2 entry, where QEMU serves PSCI over SMC, and
/// `useSmc(false)` at EL1, over HVC.
#[test]
fn use_smc_then_exit_still_powers_off_under_qemu() {
    let runs: Vec<(&str, PathBuf)> = [("use-smc-el2", "true", SMP_EL2), ("use-smc-el1", "false", "virt")]
        .into_iter()
        .map(|(name, smc, machine)| {
            let source = format!(
                "pub fn osMain[arch](deviceTree: int) -> int:\n  arch.psci.useSmc({smc})\n  return 3\n"
            );
            (machine, build(name, &source, Flags::default()))
        })
        .collect();
    if !qemu_wanted() {
        return;
    }
    for (machine, image) in &runs {
        let output = boot_image(image, machine);
        assert!(output.contains("bare-metal: exit 3"), "unexpected QEMU output on {machine}:\n{output}");
    }
}

/// `useSmc` stores the conduit over boot_entry's guess, HVC at EL1 and SMC
/// at an EL2 entry. The Rust lsc's test read the stub's word through an
/// LLVM hook; here each boot hands over the other conduit, and the next
/// PSCI call takes it, which a `useSmc` that stored nothing would not:
/// 1. at EL1, after `useSmc(true)`, `version()` is an SMC, undefined with
///    no EL3, so the stub's own vectors panic with the exception's line;
///    the panic's power-off takes the same conduit and faults again, so
///    QEMU runs on until the test stops it;
/// 2. at an EL2 entry, after `useSmc(false)`, `version()` is an HVC, which
///    traps to EL2, where the stub parks the core (`park_vectors`): QEMU
///    runs on, with nothing printed after `hvc`, until the test stops it.
///
/// (The Rust test's nonzero word other than 1 has no LightScript form:
/// `useSmc` takes a `bool`.)
#[test]
fn lscbare_psci_use_smc_stores_the_conduit_under_qemu() {
    let program = |smc: &str, said: &str| {
        format!(
            "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
             arch.psci.useSmc({smc})\n  \
             print(\"{said}\")\n  \
             version = arch.psci.version()\n  \
             print(\"version \" + version.text())\n  \
             return 0\n"
        )
    };
    let smc = build("psci-conduit-smc", &program("true", "smc"), DEV);
    let hvc = build("psci-conduit-hvc", &program("false", "hvc"), DEV);
    if !qemu_wanted() {
        return;
    }
    let (output, _) = run_qemu(&smc, "virt", 1, Duration::from_secs(5));
    assert!(
        output.contains("smc\nbare-metal: exception esr=0x")
            && output.contains("bare-metal: panic unexpected exception")
            && !output.contains("version "),
        "at EL1, `useSmc(true)` must make the next call an SMC:\n{output}"
    );
    let (output, exited) = run_qemu(&hvc, "virt,virtualization=on", 1, Duration::from_secs(5));
    assert!(!exited, "QEMU exited, so `version()` was not an HVC:\n{output}");
    assert!(
        output.contains("hvc\n") && !output.contains("version ") && !output.contains("bare-metal:"),
        "at EL2, `useSmc(false)` must make the next call an HVC:\n{output}"
    );
}

/// A program that calls both `arch.smp` operations passes `lsc check`, and
/// its native and node builds are refused.
#[test]
fn smp_operations_are_refused_on_native_and_node() {
    let source = "fn probe[arch]() -> int:\n  \
        if arch.smp.coreOnline(1):\n    \
          return 1\n  \
        return arch.smp.startCore(1, 1, 0, 0)\n\n\
        fn main(): pass\n";
    refused_on_native_and_node(&workspace("smp-on-hosted", &[("main.lsc", source)]), ARCH_ON_HOSTED);
}

/// `startCore` makes the image hold `lscbare_os_tables`, which a started
/// core's entry loads, in a program that never calls `arch.mmu.tables()`;
/// `coreOnline` alone leaves them out. The Rust lsc's test read the IR and
/// its calls; here the Image header's `image_size` shows the tables: a
/// `tables()` call adds at most 4 KiB to a program that starts a core, and
/// at least 32 KiB to one that only asks whether a core is online.
#[test]
fn smp_start_core_defines_the_os_tables_and_core_online_calls_the_platform() {
    let size = |name: &str, body: &str| {
        image_size(&build(
            name,
            &format!("pub fn osMain[arch](deviceTree: int) -> int:\n  {body}"),
            Flags::default(),
        ))
    };
    let start = "r = arch.smp.startCore(1, 1, 0, 0)\n  return r\n";
    let online = "if arch.smp.coreOnline(1):\n    return 1\n  return 0\n";
    let tables = "t = arch.mmu.tables()\n  ";
    let (start_only, start_and_tables) = (
        size("smp-tables-start", start),
        size("smp-tables-start-and-tables", format!("{tables}{start}").as_str()),
    );
    assert!(
        start_and_tables <= start_only + 4096,
        "image_size {start_only} with `startCore` and {start_and_tables} with `tables()` too"
    );
    let (online_only, online_and_tables) = (
        size("smp-tables-online", online),
        size("smp-tables-online-and-tables", format!("{tables}{online}").as_str()),
    );
    assert!(
        online_and_tables >= online_only + 32768,
        "image_size {online_only} with `coreOnline` and {online_and_tables} with `tables()` too"
    );
}

/// The program text that the started-core tests share.
/// - `osTablesWith(tcr)` maps the first 2 GiB in `lscbare_os_tables`, one
///   L1 block each: Device-nGnRnE for the first, where the PL011 and the
///   GIC are, and Normal write-back for the second, where QEMU `virt` puts
///   RAM and the image. It then switches to them with `tcr`, as
///   `startCore` requires. `osTables()` keeps the stub's TCR_EL1.
/// - `waitOnline(index)` polls `arch.smp.coreOnline(index)` for up to 1 s,
///   by the virtual counter and CNTFRQ_EL0, and returns its last answer.
const SMP_PRELUDE: &str = "fn osTablesWith[arch](tcr: uint64):\n  \
    t = arch.mmu.tables()\n  \
    deviceEntry: uint64 = 0x0060_0000_0000_0701\n  \
    normalEntry: uint64 = 0x0000_0000_4000_0705\n  \
    arch.mmio.write64(t, deviceEntry)\n  \
    arch.mmio.write64(t.add(8, saturate), normalEntry)\n  \
    arch.mmu.switchTables(t, tcr)\n\n\
    fn osTables[arch]():\n  \
    osTablesWith(arch.sysreg.readTcrEl1())\n\n\
    fn waitOnline[arch](index: uint64) -> bool:\n  \
    freq = arch.sysreg.readCntfrqEl0()\n  \
    start = arch.sysreg.readCntvctEl0()\n  \
    while arch.sysreg.readCntvctEl0().sub(start, saturate) < freq:\n    \
      if arch.smp.coreOnline(index):\n      \
        return true\n  \
    return arch.smp.coreOnline(index)\n\n";

/// `osCore`'s parameters, as its shape names them.
const OS_CORE_PARAMS: &str = "index: uint64, word0: uint64, word1: uint64";

/// The started-core tests' mailboxes: `lscbare_os_tables` + 8 KiB, its
/// third page. [SMP_PRELUDE] maps with two L1 entries at the start of the
/// first page, so the rest of the 36 KiB, zeroed and mapped Normal, is free
/// for the tests' words, and `[irq]` code can find it.
const OS_CORE_MAILBOX: &str = "arch.mmu.tables().add(8192, saturate)";

/// The exception entry's frame, which an `[irq]` handler's `frame` points
/// at, just below the exception stack's top.
const EXCEPTION_FRAME: u64 = 272;

/// `osMain` for `cores` QEMU CPUs: it reads `coreOnline` for the boot core,
/// for index 512, and for each other index before its start; then starts
/// each core `i` as target `i` at index `i`, and waits for it.
fn smp_online_program(cores: u32) -> String {
    format!(
        "{SMP_PRELUDE}pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         osTables()\n  \
         if arch.smp.coreOnline(0):\n    \
           print(\"core 0 online\")\n  \
         if not arch.smp.coreOnline(512):\n    \
           print(\"core 512 offline\")\n  \
         let i: uint64 = 1\n  \
         while i < {cores}:\n    \
           if arch.smp.coreOnline(i):\n      \
             print(\"core \" + i.text() + \" online before startCore\")\n    \
           r = arch.smp.startCore(i, i, 0, 0)\n    \
           print(\"start \" + i.text() + \" \" + r.text())\n    \
           if waitOnline(i):\n      \
             print(\"core \" + i.text() + \" online\")\n    \
           else:\n      \
             print(\"core \" + i.text() + \" offline\")\n    \
           now i = i + 1\n  \
         if not arch.smp.coreOnline({cores}):\n    \
           print(\"core {cores} offline\")\n  \
         return 0\n"
    )
}

/// At `-smp 2` and `-smp 4`, entered at EL1 and at EL2, `startCore` returns
/// 0 for each other core, and each comes online within 1 s. `coreOnline` is
/// true for index 0 and false for 512 and for an index not yet started.
#[test]
fn smp_cores_come_online_at_el1_and_el2() {
    let images: Vec<(u32, PathBuf)> = [2, 4]
        .into_iter()
        .map(|cores| (cores, build(&format!("smp-online-{cores}"), &smp_online_program(cores), DEV)))
        .collect();
    if !qemu_wanted() {
        return;
    }
    for (cores, image) in &images {
        let mut expected = "core 0 online\ncore 512 offline\n".to_string();
        for i in 1..*cores {
            expected += &format!("start {i} 0\ncore {i} online\n");
        }
        expected += &format!("core {cores} offline\nbare-metal: exit 0");
        for machine in [GIC_V3, SMP_EL2] {
            let (output, exited) = run_qemu(image, machine, *cores, Duration::from_secs(20));
            assert!(exited, "qemu-system-aarch64 did not exit within 20s; output so far:\n{output}");
            assert!(
                output.contains(&expected),
                "-smp {cores} on {machine}: unexpected QEMU output:\n{output}"
            );
        }
    }
}

/// PSCI's ALREADY_ON (-4) and INVALID_PARAMETERS (-2) come back from
/// `startCore` sign-extended, and each gives its index back. At `-smp 4`:
/// target 1 again, at index 2, is -4, and index 2 then starts target 2;
/// target 0, the boot core, is -4 at index 3, which then starts target 3.
/// At `-smp 2`: target 7 does not exist, so -2 at index 4, which then
/// starts target 1. An index kept after the error would panic as in use.
#[test]
fn smp_already_on_and_a_missing_target_give_the_index_back() {
    let four = format!(
        "{SMP_PRELUDE}pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         osTables()\n  \
         print(\"a \" + arch.smp.startCore(1, 1, 0, 0).text())\n  \
         if waitOnline(1):\n    \
           print(\"core 1 online\")\n  \
         print(\"b \" + arch.smp.startCore(1, 2, 0, 0).text())\n  \
         if not arch.smp.coreOnline(2):\n    \
           print(\"core 2 offline\")\n  \
         print(\"c \" + arch.smp.startCore(0, 3, 0, 0).text())\n  \
         print(\"d \" + arch.smp.startCore(2, 2, 0, 0).text())\n  \
         if waitOnline(2):\n    \
           print(\"core 2 online\")\n  \
         print(\"e \" + arch.smp.startCore(3, 3, 0, 0).text())\n  \
         if waitOnline(3):\n    \
           print(\"core 3 online\")\n  \
         return 0\n"
    );
    let two = format!(
        "{SMP_PRELUDE}pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         osTables()\n  \
         print(\"a \" + arch.smp.startCore(7, 4, 0, 0).text())\n  \
         if not arch.smp.coreOnline(4):\n    \
           print(\"core 4 offline\")\n  \
         print(\"b \" + arch.smp.startCore(1, 4, 0, 0).text())\n  \
         if waitOnline(4):\n    \
           print(\"core 4 online\")\n  \
         return 0\n"
    );
    let runs = [
        (
            build("smp-already-on", &four, DEV),
            4,
            "a 0\ncore 1 online\nb -4\ncore 2 offline\nc -4\nd 0\ncore 2 online\ne 0\ncore 3 online\nbare-metal: exit 0",
        ),
        (
            build("smp-invalid-target", &two, DEV),
            2,
            "a -2\ncore 4 offline\nb 0\ncore 4 online\nbare-metal: exit 0",
        ),
    ];
    if !qemu_wanted() {
        return;
    }
    for (image, cores, expected) in &runs {
        let (output, exited) = run_qemu(image, GIC_V3, *cores, Duration::from_secs(20));
        assert!(exited, "qemu-system-aarch64 did not exit within 20s; output so far:\n{output}");
        assert!(output.contains(expected), "-smp {cores}: unexpected QEMU output:\n{output}");
    }
}

/// Each refusal of `startCore` panics with a line that names its index or
/// register, then exits 101: an index already in use (index 1, with target
/// 2, which does not exist at `-smp 2`: the index is checked first), index
/// 0, index 512, and the MMU check: no switch to `lscbare_os_tables`
/// (TTBR0_EL1), a TCR_EL1 with TBI0 (bit 37) set, a MAIR_EL1 with
/// attribute 2 set, and SCTLR_EL1 with the MMU off.
#[test]
fn smp_start_core_panics_name_the_index_and_the_register() {
    let start = "print(\"returned \" + arch.smp.startCore(1, 1, 0, 0).text())\n";
    let cases = [
        (
            "smp-panic-used",
            "osTables()\n  \
             if arch.smp.startCore(1, 1, 0, 0) == 0 and waitOnline(1):\n    \
               print(\"core 1 online\")\n  \
             print(\"returned \" + arch.smp.startCore(2, 1, 0, 0).text())\n"
                .to_string(),
            "core 1 online\nbare-metal: panic startCore: index 0x0000000000000001 is already in use\n",
            "",
        ),
        (
            "smp-panic-zero",
            "osTables()\n  print(\"returned \" + arch.smp.startCore(1, 0, 0, 0).text())\n".to_string(),
            "bare-metal: panic startCore: index 0x0000000000000000 is the boot core's\n",
            "",
        ),
        (
            "smp-panic-512",
            "osTables()\n  print(\"returned \" + arch.smp.startCore(1, 512, 0, 0).text())\n".to_string(),
            "bare-metal: panic startCore: index 0x0000000000000200 is not below 512\n",
            "",
        ),
        (
            "smp-panic-ttbr0",
            start.to_string(),
            "bare-metal: panic startCore: TTBR0_EL1 0x",
            " is not lscbare_os_tables\n",
        ),
        (
            "smp-panic-tcr",
            format!("osTablesWith(arch.sysreg.readTcrEl1().bitOr(0x20_0000_0000))\n  {start}"),
            "bare-metal: panic startCore: TCR_EL1 0x",
            " is not the boot stub's\n",
        ),
        (
            "smp-panic-mair",
            format!(
                "osTables()\n  arch.sysreg.writeMairEl1(arch.sysreg.readMairEl1().bitOr(0x44_0000))\n  {start}"
            ),
            "bare-metal: panic startCore: MAIR_EL1 0x000000000044ff04 is not the boot stub's\n",
            "",
        ),
        (
            "smp-panic-mmu-off",
            format!(
                "osTables()\n  \
                 arch.sysreg.writeSctlrEl1(arch.sysreg.readSctlrEl1().bitAnd(0xffff_ffff_ffff_fffe))\n  {start}"
            ),
            "bare-metal: panic startCore: SCTLR_EL1 0x",
            " has the MMU off\n",
        ),
    ];
    let images: Vec<PathBuf> = cases
        .iter()
        .map(|(name, body, ..)| {
            let source = format!(
                "{SMP_PRELUDE}pub fn osMain[log, arch](deviceTree: int) -> int:\n  {body}  return 0\n"
            );
            build(name, &source, DEV)
        })
        .collect();
    if !qemu_wanted() {
        return;
    }
    for ((name, _, line, rest), image) in cases.iter().zip(&images) {
        let (output, exited) = run_qemu(image, GIC_V3, 2, Duration::from_secs(20));
        assert!(exited, "{name}: qemu-system-aarch64 did not exit within 20s; output so far:\n{output}");
        let at = output.find(line).unwrap_or_else(|| panic!("{name}: no {line:?} in:\n{output}"));
        let after = &output[at + line.len()..];
        let tail = if rest.is_empty() {
            after
        } else {
            let hex = after.get(..16).unwrap_or_else(|| panic!("{name}: no value in:\n{output}"));
            let value =
                u64::from_str_radix(hex, 16).unwrap_or_else(|_| panic!("{name}: `{hex}` in:\n{output}"));
            if *name == "smp-panic-tcr" {
                assert_eq!(
                    value & 0xffff_ffff,
                    0x8080_3519,
                    "{name}: TCR_EL1 {value:#x} keeps the stub's low half"
                );
                assert_ne!(value & (1 << 37), 0, "{name}: TCR_EL1 {value:#x} has TBI0");
            }
            if *name == "smp-panic-mmu-off" {
                assert_eq!(value & 1, 0, "{name}: SCTLR_EL1 {value:#x} has M clear");
            }
            after[16..]
                .strip_prefix(rest)
                .unwrap_or_else(|| panic!("{name}: no {rest:?} after {line:?}:\n{output}"))
        };
        assert!(tail.starts_with("bare-metal: exit 101"), "{name}: unexpected QEMU output:\n{output}");
        assert!(!output.contains("returned"), "{name}: startCore returned:\n{output}");
    }
}

/// At `-smp 4`, entered at EL1 and at EL2, each started core runs `osCore`
/// with what `startCore` gave it, and its block reads back once it is
/// online:
/// - `osCore` records, in a 128-byte box per index in the tables' third
///   page, its index and both words, `VBAR_EL1`, which is
///   `arch.vectors.table()`, `SCTLR_EL1`, which has M, C and I, and that
///   its core is not online yet;
/// - the block, which [CORE_SLOT] finds through `lscbare_cpus`: its layout
///   (`exception_stack_top` 16 KiB above the scheduler stack's top, the
///   block 64-aligned within 64 bytes above that), the exception stack's
///   bound (its bottom + 1 KiB), `online` = 1, `target`, the canary at the
///   scheduler stack's bottom, and 0 in the reserved bytes.
///
/// The Rust lsc's test also read SPSel, sp, DAIF and the block's bound
/// during the call, in an `osCore` written in LLVM IR; no LightScript code
/// reads them.
#[test]
fn smp_os_core_runs_with_the_block_the_boot_core_filled() {
    let source = format!(
        "{SMP_PRELUDE}{CORE_SLOT}fn seenBox[irq, arch](index: uint64) -> uint64:\n  \
         return arch.mmu.tables().add(8192, saturate).add(index.mul(128, saturate), saturate)\n\n\
         pub fn osCore[irq, arch]({OS_CORE_PARAMS}):\n  \
         seen = seenBox(index)\n  \
         arch.mmio.write64(seen, index)\n  \
         arch.mmio.write64(seen.add(8, saturate), word0)\n  \
         arch.mmio.write64(seen.add(16, saturate), word1)\n  \
         arch.mmio.write64(seen.add(24, saturate), arch.sysreg.readVbarEl1())\n  \
         arch.mmio.write64(seen.add(32, saturate), arch.sysreg.readSctlrEl1())\n  \
         if arch.smp.coreOnline(index):\n    \
           arch.mmio.write64(seen.add(40, saturate), 1)\n  \
         else:\n    \
           arch.mmio.write64(seen.add(40, saturate), 2)\n\n\
         fn seenWord[arch](index: uint64, k: uint64) -> uint64:\n  \
         return arch.mmio.read64(arch.mmu.tables().add(8192, saturate).add(index.mul(128, saturate), saturate).add(k.mul(8, saturate), saturate))\n\n\
         fn blockWord[arch](block: uint64, offset: uint64) -> uint64:\n  \
         return arch.mmio.read64(block.add(offset, saturate))\n\n\
         fn wrong[log](i: uint64, field: str) -> bool:\n  \
         print(\"core \" + i.text() + \" \" + field)\n  \
         return false\n\n\
         fn checkCore[log, arch](i: uint64) -> bool:\n  \
         slot = coreSlot(i, i.add(0x1000, saturate), i.add(0x2000, saturate))\n  \
         if slot == 0:\n    \
           return wrong(i, \"block not found\")\n  \
         let ok = true\n  \
         block = arch.mmio.read64(slot)\n  \
         scheduler_top = blockWord(block, 72)\n  \
         bottom = scheduler_top.sub(65536, saturate)\n  \
         exception_top = blockWord(block, 48)\n  \
         if seenWord(i, 0) != i:\n    \
           now ok = wrong(i, \"index\")\n  \
         if seenWord(i, 1) != i.add(0x1000, saturate):\n    \
           now ok = wrong(i, \"word0\")\n  \
         if seenWord(i, 2) != i.add(0x2000, saturate):\n    \
           now ok = wrong(i, \"word1\")\n  \
         if seenWord(i, 3) != arch.vectors.table():\n    \
           now ok = wrong(i, \"vbar\")\n  \
         if seenWord(i, 4).bitAnd(0x1005) != 0x1005:\n    \
           now ok = wrong(i, \"sctlr\")\n  \
         if seenWord(i, 5) != 2:\n    \
           now ok = wrong(i, \"online during osCore\")\n  \
         if exception_top != scheduler_top.add(16384, saturate):\n    \
           now ok = wrong(i, \"exception_stack_top\")\n  \
         if block.bitAnd(63) != 0 or block < exception_top or block >= exception_top.add(64, saturate):\n    \
           now ok = wrong(i, \"block\")\n  \
         if blockWord(block, 56) != exception_top.sub(16384, saturate).add(1024, saturate):\n    \
           now ok = wrong(i, \"exception_stack_limit\")\n  \
         if blockWord(block, 64) != 1:\n    \
           now ok = wrong(i, \"online\")\n  \
         if blockWord(block, 80) != i:\n    \
           now ok = wrong(i, \"target\")\n  \
         if arch.mmio.read64(bottom) != 0x5afe_c0de:\n    \
           now ok = wrong(i, \"canary\")\n  \
         let at: uint64 = 104\n  \
         while at < 128:\n    \
           if blockWord(block, at) != 0:\n      \
             now ok = wrong(i, at.text())\n    \
           now at = at + 8\n  \
         return ok\n\n\
         pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         osTables()\n  \
         let ok = true\n  \
         let i: uint64 = 1\n  \
         while i < 4:\n    \
           r = arch.smp.startCore(i, i, i.add(0x1000, saturate), i.add(0x2000, saturate))\n    \
           if r != 0:\n      \
             now ok = wrong(i, \"start \" + r.text())\n    \
           elif not waitOnline(i):\n      \
             now ok = wrong(i, \"offline\")\n    \
           elif not checkCore(i):\n      \
             now ok = false\n    \
           now i = i + 1\n  \
         if ok:\n    \
           print(\"osCore ok\")\n  \
         return 0\n"
    );
    let image = build("smp-os-core", &source, DEV);
    if !qemu_wanted() {
        return;
    }
    for machine in [GIC_V3, SMP_EL2] {
        let (output, exited) = run_qemu(&image, machine, 4, Duration::from_secs(20));
        assert!(exited, "qemu-system-aarch64 did not exit within 20s; output so far:\n{output}");
        assert!(
            output.contains("osCore ok\nbare-metal: exit 0"),
            "{machine}: unexpected QEMU output:\n{output}"
        );
    }
}

/// The rest of the Rust lsc's `smp_os_core_runs_with_the_block_the_boot_core_filled`
/// (a follow-up), which read them with an LLVM hook in its
/// `lscbare_os_core`: a started core runs `osCore` with SPSel 0, so on
/// SP_EL0, with sp just below its block's `scheduler_stack_top` (72), and
/// with DAIF's D, I and F set and A clear (0x2c0: SError unmasked, IRQs
/// still masked). At `-smp 2`, entered at EL1 and at EL2, core 1's `osCore`
/// tells the boot core it runs (its mailbox's word 1) and spins on a word
/// nobody writes; the boot core prints core 1's `scheduler_stack_top`
/// ([CORE_SLOT]) and ends the run. QMP's `info registers` reads core 1's
/// state where QEMU stopped it, inside `osCore`: its `PSTATE`, which QEMU
/// shows with `EL1t` for SPSel 0, and its `SP`.
#[test]
fn smp_os_core_runs_at_el1t_on_its_scheduler_stack_with_irqs_masked() {
    let source = format!(
        "{SMP_PRELUDE}{CORE_SLOT}pub fn osCore[irq, arch]({OS_CORE_PARAMS}):\n  \
         arch.mmio.write64(word1, 1)\n  \
         let spins: uint64 = 0\n  \
         while arch.mmio.read64(word1) != 2:\n    \
           now spins = spins.add(1, saturate)\n\n\
         pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         osTables()\n  \
         box = {OS_CORE_MAILBOX}\n  \
         r = arch.smp.startCore(1, 1, 0x5eed, box)\n  \
         if r != 0:\n    \
           return r\n  \
         let spins = 0\n  \
         while arch.mmio.read64(box) != 1:\n    \
           now spins = spins.add(1, saturate)\n  \
         slot = coreSlot(1, 0x5eed, box)\n  \
         if slot == 0:\n    \
           print(\"core 1 block not found\")\n    \
           return 1\n  \
         print(\"core 1 scheduler top \" + arch.mmio.read64(arch.mmio.read64(slot).add(72, saturate)).text())\n  \
         return 0\n"
    );
    let image = build("smp-os-core-state", &source, DEV);
    if !qemu_wanted() {
        return;
    }
    for (machine, level) in [(GIC_V3, "el1"), (SMP_EL2, "el2")] {
        let console = dir().join(format!("smp-os-core-state-{level}.txt"));
        let (output, replies) = smp_qemu_after_power_off(&image, machine, 2, &console, |_| {
            vec![("info registers".to_string(), 1)]
        });
        println!("{machine}:\n{output}\nQMP:\n{}", replies.join("\n"));
        assert!(output.contains("bare-metal: exit 0"), "{machine}: unexpected console:\n{output}");
        let top = console_number(&output, "core 1 scheduler top ");
        let registers = replies.first().unwrap_or_else(|| panic!("{machine}: no QMP reply"));
        let at =
            registers.find("PSTATE=").unwrap_or_else(|| panic!("{machine}: no PSTATE in:\n{registers}")) + 7;
        let pstate = u32::from_str_radix(registers.get(at..at + 8).unwrap_or(""), 16)
            .unwrap_or_else(|_| panic!("{machine}: no PSTATE value in:\n{registers}"));
        assert_eq!(
            pstate & 0xf,
            0b0100,
            "{machine}: core 1 must run osCore at EL1 with SPSel 0 (EL1t):\n{registers}"
        );
        assert!(registers.contains("EL1t"), "{machine}: QEMU must show EL1t:\n{registers}");
        assert_eq!(pstate & 0x3c0, 0x2c0, "{machine}: DAIF must be D, I and F (0x2c0):\n{registers}");
        let sp = smp_sp(registers);
        assert!(
            sp <= top && sp >= top.saturating_sub(4096),
            "{machine}: osCore's sp {sp:#x} must be just below its scheduler stack's top {top:#x}"
        );
    }
}

/// The text of a QMP reply line `{"return": "..."}`, unescaped, or the line
/// itself where it is not one, as an error is.
fn smp_qmp_text(line: &str) -> String {
    let Some(body) = line.strip_prefix(r#"{"return": ""#).and_then(|rest| rest.strip_suffix(r#""}"#)) else {
        return line.to_string();
    };
    let mut text = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => text.push('\n'),
            Some('r') => {}
            Some('t') => text.push('\t'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                text.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
            }
            Some(other) => text.push(other),
            None => {}
        }
    }
    text
}

/// The next line from `lines` that `wanted` takes, before `deadline`.
fn smp_qmp_line(
    lines: &std::sync::mpsc::Receiver<String>,
    deadline: Instant,
    wanted: impl Fn(&str) -> bool,
) -> Option<String> {
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        match lines.recv_timeout(left) {
            Ok(line) if wanted(&line) => return Some(line),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

/// Runs `image` on `cores` CPUs with QMP on stdio, its console in the file
/// `console`, and `-no-shutdown`, so that the guest's power-off stops the
/// machine and keeps each CPU's state. QEMU starts stopped (`-S`) and runs
/// (`cont`) only once QMP has answered `qmp_capabilities`: QEMU sends no
/// event before that, and these guests power off within milliseconds. It
/// waits up to 20 s for QMP's SHUTDOWN event, then sends each command that
/// `commands` makes of the console so far, a monitor command line and the
/// CPU it reads, and `quit`. Returns the console and each command's reply.
fn smp_qemu_after_power_off(
    image: &Path,
    machine: &str,
    cores: u32,
    console: &Path,
    commands: impl FnOnce(&str) -> Vec<(String, u32)>,
) -> (String, Vec<String>) {
    use std::io::{BufRead, Write};
    let mut serial = std::ffi::OsString::from("file:");
    serial.push(console);
    let mut child = Command::new("qemu-system-aarch64")
        .args(["-M", machine, "-cpu", "cortex-a72", "-smp"])
        .arg(cores.to_string())
        .args(["-m", "256M", "-display", "none", "-monitor", "none", "-qmp", "stdio", "-serial"])
        .arg(serial)
        .args(["-no-reboot", "-no-shutdown", "-S", "-nic", "none", "-kernel"])
        .arg(image)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("qemu-system-aarch64 must start");
    note_qemu_boot(image, machine);
    let mut qmp = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (sender, lines) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    writeln!(qmp, r#"{{"execute":"qmp_capabilities"}}"#).unwrap();
    let negotiated = smp_qmp_line(&lines, Instant::now() + Duration::from_secs(20), |line| {
        line.starts_with(r#"{"return""#)
    });
    let shutdown = negotiated.as_ref().and_then(|_| {
        writeln!(qmp, r#"{{"execute":"cont"}}"#).unwrap();
        smp_qmp_line(&lines, Instant::now() + Duration::from_secs(20), |line| {
            line.contains(r#""event": "SHUTDOWN""#)
        })
    });
    let mut replies = Vec::new();
    if shutdown.is_some() {
        let so_far = std::fs::read_to_string(console).unwrap_or_default();
        for (command, cpu) in commands(so_far.as_str()) {
            writeln!(
                qmp,
                r#"{{"execute":"human-monitor-command","arguments":{{"command-line":"{command}","cpu-index":{cpu}}}}}"#
            )
            .unwrap();
            let reply = smp_qmp_line(&lines, Instant::now() + Duration::from_secs(10), |line| {
                line.starts_with(r#"{"return": ""#) || line.starts_with(r#"{"error""#)
            });
            let Some(reply) = reply else {
                replies.push(format!("no QMP reply to `{command}`"));
                break;
            };
            replies.push(smp_qmp_text(&reply));
        }
        writeln!(qmp, r#"{{"execute":"quit"}}"#).ok();
    }
    drop(qmp);
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait().ok().flatten().is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill().ok();
    child.wait().ok();
    drop(lines);
    reader.join().ok();
    let output = std::fs::read_to_string(console).unwrap_or_default();
    assert!(negotiated.is_some(), "QMP did not answer qmp_capabilities within 20 s; console:\n{output}");
    assert!(shutdown.is_some(), "QEMU did not power off within 20 s; console:\n{output}");
    (output, replies)
}

/// The 16 hex digits after ` SP=` in a QMP `info registers` reply.
fn smp_sp(registers: &str) -> u64 {
    let at = registers.find(" SP=").unwrap_or_else(|| panic!("no SP in:\n{registers}")) + 4;
    u64::from_str_radix(registers.get(at..at + 16).unwrap_or(""), 16)
        .unwrap_or_else(|_| panic!("no SP value in:\n{registers}"))
}

/// A vector panic on a started core takes its sp from the core's block, not
/// from the boot core's `__exception_stack_top`. At `-smp 2`, entered at
/// EL1 and at EL2, `osMain` prints the boot core's exception stack's top
/// ([BOOT_BLOCK]), starts core 1, prints core 1's top ([CORE_SLOT]), then
/// lets core 1's `osCore` read [UNMAPPED]; with no `onSync`, that panics as
/// vector 0. The Rust lsc's test had the tops from an LLVM hook and the
/// ELF's symbols. After core 1's panic powers the machine off:
/// 1. the console has the panic line, a level 0 translation fault at
///    [UNMAPPED], and core 1's top is not on the boot core's exception
///    stack;
/// 2. core 1's sp at its PSCI `SYSTEM_OFF` (QMP `info registers`) is that
///    top: the panic path's UART calls each restore sp;
/// 3. the 48 bytes just below the boot core's exception stack's top, where
///    a panic on that stack would put `uart_putdec`'s frame, are still 0
///    (QMP `xp`).
#[test]
fn smp_a_vector_panic_on_a_started_core_runs_on_its_own_exception_stack() {
    let source = format!(
        "{SMP_PRELUDE}{BOOT_BLOCK}{CORE_SLOT}pub fn osCore[irq, arch]({OS_CORE_PARAMS}):\n  \
         let spins: uint64 = 0\n  \
         while arch.mmio.read64(word1) == 0:\n    \
           now spins = spins.add(1, saturate)\n  \
         fault = arch.mmio.read64(word0)\n\n\
         pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         boot = bootBlock()\n  \
         if boot == 0:\n    \
           print(\"no boot block\")\n    \
           return 1\n  \
         print(\"boot exception stack top \" + arch.mmio.read64(boot.add(48, saturate)).text())\n  \
         osTables()\n  \
         go = {OS_CORE_MAILBOX}\n  \
         r = arch.smp.startCore(1, 1, {UNMAPPED}, go)\n  \
         if r != 0:\n    \
           return r\n  \
         slot = coreSlot(1, {UNMAPPED}, go)\n  \
         if slot == 0:\n    \
           print(\"core 1 block not found\")\n    \
           return 1\n  \
         print(\"core 1 exception stack top \" + arch.mmio.read64(arch.mmio.read64(slot).add(48, saturate)).text())\n  \
         print(\"core 1 go\")\n  \
         arch.mmio.write64(go, 1)\n  \
         let spins = 0\n  \
         while not arch.smp.coreOnline(1):\n    \
           now spins = spins.add(1, saturate)\n  \
         return spins\n"
    );
    let image = build("smp-vector-panic", &source, DEV);
    if !qemu_wanted() {
        return;
    }
    for (machine, level) in [(GIC_V3, "el1"), (SMP_EL2, "el2")] {
        let console = dir().join(format!("smp-vector-panic-{level}.txt"));
        let (output, replies) = smp_qemu_after_power_off(&image, machine, 2, &console, |so_far| {
            let mut commands = vec![("info registers".to_string(), 1)];
            if let Some(top) = console_value(so_far, "boot exception stack top ") {
                commands.push((format!("xp /6gx {:#x}", top.saturating_sub(48)), 0));
            }
            commands
        });
        println!("{machine}:\n{output}\nQMP:\n{}", replies.join("\n"));

        // 1.
        let boot_top = console_number(&output, "boot exception stack top ");
        let top = console_number(&output, "core 1 exception stack top ");
        for expected in ["core 1 go\nbare-metal: panic vector 0 ESR=0x", "04 ELR=0x"] {
            assert!(output.contains(expected), "{machine}: no {expected:?} in:\n{output}");
        }
        let ending = format!("{UNMAPPED_FAR}\nbare-metal: exit 101");
        assert!(output.contains(&ending), "{machine}: no {ending:?} in:\n{output}");
        assert_eq!(top % 16, 0, "{machine}: core 1's exception_stack_top {top:#x}");
        assert!(
            !(boot_top.saturating_sub(16384)..=boot_top).contains(&top),
            "{machine}: core 1's exception_stack_top {top:#x} is on the boot core's exception stack, below {boot_top:#x}"
        );

        // 2.
        assert_eq!(replies.len(), 2, "{machine}: QMP replies: {replies:?}");
        let sp = smp_sp(&replies[0]);
        assert_eq!(
            sp, top,
            "{machine}: core 1 panicked with sp {sp:#x}, not its exception_stack_top {top:#x}"
        );

        // 3.
        let words: Vec<u64> = replies[1]
            .lines()
            .filter_map(|line| line.split_once(": "))
            .flat_map(|(_, values)| values.split_whitespace())
            .map(|word| u64::from_str_radix(word.trim_start_matches("0x"), 16).unwrap())
            .collect();
        assert_eq!(words, [0; 6], "{machine}: the top of the boot core's exception stack:\n{}", replies[1]);
    }
}

/// A parked core must not keep a host CPU busy under QEMU's TCG, which runs
/// `wfe` as a yield. At `-smp 4`, three cores park while the boot core
/// busy-waits 2 s on the counter, so QEMU should use about one host CPU
/// (with the parked cores in a `wfe` loop it used about four); the bound is
/// under two on average. Host load only lowers QEMU's CPU time against its
/// wall time, so it cannot make this fail. Linux only: it reads QEMU's CPU
/// time through `/usr/bin/time -f`.
#[test]
fn smp_parked_cores_do_not_keep_a_host_cpu_busy() {
    let program = format!(
        "{SMP_PRELUDE}pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         osTables()\n  \
         let i: uint64 = 1\n  \
         while i < 4:\n    \
           r = arch.smp.startCore(i, i, 0, 0)\n    \
           if r != 0 or not waitOnline(i):\n      \
             print(\"core \" + i.text() + \" not online\")\n      \
             return 1\n    \
           now i = i + 1\n  \
         freq = arch.sysreg.readCntfrqEl0()\n  \
         start = arch.sysreg.readCntvctEl0()\n  \
         while arch.sysreg.readCntvctEl0().sub(start, saturate) < freq.mul(2, saturate):\n    \
           now i = i + 0\n  \
         print(\"held\")\n  \
         return 0\n"
    );
    let image = build("smp-park-cpu", &program, DEV);
    if !qemu_wanted() || !cfg!(target_os = "linux") || !Path::new("/usr/bin/time").exists() {
        return;
    }
    let times = dir().join("smp-park-cpu.time");
    let output = Command::new("/usr/bin/time")
        .args(["-f", "%U %S %e", "-o"])
        .arg(&times)
        .args(["qemu-system-aarch64", "-M", GIC_V3, "-cpu", "cortex-a72", "-smp", "4"])
        .args(["-m", "256M", "-nographic", "-no-reboot", "-nic", "none", "-kernel"])
        .arg(&image)
        .stdin(Stdio::null())
        .output()
        .expect("/usr/bin/time must start qemu-system-aarch64");
    note_qemu_boot(&image, GIC_V3);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("held\nbare-metal: exit 0"), "unexpected QEMU output:\n{stdout}");
    let text = std::fs::read_to_string(&times).unwrap();
    let fields: Vec<f64> =
        text.lines().last().unwrap_or("").split_whitespace().filter_map(|f| f.parse().ok()).collect();
    assert_eq!(fields.len(), 3, "expected `user system wall` from /usr/bin/time: {text:?}");
    let (cpu, wall) = (fields[0] + fields[1], fields[2]);
    println!("-smp 4, 3 cores parked, boot core holding 2 s: {cpu:.2} s CPU over {wall:.2} s wall");
    assert!(wall >= 2.0, "the hold should take at least 2 s of wall time: {wall}");
    assert!(cpu < 2.0 * wall, "parked cores keep host CPUs busy: {cpu:.2} s CPU over {wall:.2} s wall");
}

/// `osCore`'s shape: a definition that lacks `irq` or `arch`, is not `pub`,
/// takes other than three `uint64`s, or returns a value gets the shape
/// message, which, unlike the exception handlers', names `arch` as
/// required. The right shape, its capabilities in either order, builds,
/// and a started core runs it in place of the stub's weak `ret`. The Rust
/// lsc's test read the thunk in the IR and the linked code; here `osCore`
/// stores `word0` in `word1`'s mailbox, which stays 0 in the same program
/// without `osCore`, whose core still comes online.
#[test]
fn os_core_shape_is_checked_and_its_thunk_replaces_the_weak_default() {
    let shape = "`osCore` must read `pub fn osCore[irq, arch](index: uint64, word0: uint64, word1: uint64)`";
    let refused = [
        format!("pub fn osCore[arch]({OS_CORE_PARAMS}): pass\n"),
        format!("pub fn osCore[irq]({OS_CORE_PARAMS}): pass\n"),
        format!("pub fn osCore({OS_CORE_PARAMS}): pass\n"),
        format!("fn osCore[irq, arch]({OS_CORE_PARAMS}): pass\n"),
        "pub fn osCore[irq, arch](index: uint64): pass\n".to_string(),
        "pub fn osCore[irq, arch](index: uint64, word0: uint64): pass\n".to_string(),
        format!("pub fn osCore[irq, arch]({OS_CORE_PARAMS}, word2: uint64): pass\n"),
        "pub fn osCore[irq, arch](index: int, word0: uint64, word1: uint64): pass\n".to_string(),
        "pub fn osCore[irq, arch](index: uint64, word0: uint64, word1: uint32): pass\n".to_string(),
        format!("pub fn osCore[irq, arch]({OS_CORE_PARAMS}) -> uint64: index\n"),
    ];
    for (k, handler) in refused.iter().enumerate() {
        let source = format!("{handler}\n{OS_MAIN_RETURNS_7}");
        let line = refusal(&format!("os-core-shape-{k}"), &source);
        assert!(line.ends_with(shape), "unexpected refusal: {line}\n{source}");
    }
    let program = |os_core: &str| {
        format!(
            "{SMP_PRELUDE}{os_core}pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
             osTables()\n  \
             box = {OS_CORE_MAILBOX}\n  \
             r = arch.smp.startCore(1, 1, 0x5eed, box)\n  \
             if r == 0 and waitOnline(1):\n    \
               print(\"core 1 online, mailbox \" + arch.mmio.read64(box).text())\n  \
             return 0\n"
        )
    };
    let strong =
        format!("pub fn osCore[arch, irq]({OS_CORE_PARAMS}):\n  arch.mmio.write64(word1, word0)\n\n");
    let runs = [
        (build("os-core-strong", &program(strong.as_str()), DEV), 0x5eed),
        (build("os-core-weak", &program(""), DEV), 0),
    ];
    if !qemu_wanted() {
        return;
    }
    for (image, mailbox) in &runs {
        let (output, exited) = run_qemu(image, GIC_V3, 2, Duration::from_secs(20));
        assert!(exited, "qemu-system-aarch64 did not exit within 20s; output so far:\n{output}");
        let expected = format!("core 1 online, mailbox {mailbox}\nbare-metal: exit 0");
        assert!(output.contains(&expected), "{}: expected {expected:?}:\n{output}", image.display());
    }
}

/// `osMain` for `cores` QEMU CPUs, whose own `osCore` reports to the boot
/// core. Core `i` starts as target `i` at index `i`, with `word0` =
/// 0x5eed_0000 + `i` and `word1` = its 64-byte mailbox. `osCore` writes
/// there its three arguments, `MPIDR_EL1`, `arch.cpu.index()`, and 1 if
/// `coreOnline` of its own index is true, else 2. The boot core reads the
/// mailbox once `coreOnline(i)` is true.
fn os_core_mailbox_program(cores: u32) -> String {
    format!(
        "{SMP_PRELUDE}pub fn osCore[irq, arch]({OS_CORE_PARAMS}):\n  \
         arch.mmio.write64(word1, index)\n  \
         arch.mmio.write64(word1.add(8, saturate), word0)\n  \
         arch.mmio.write64(word1.add(16, saturate), word1)\n  \
         arch.mmio.write64(word1.add(24, saturate), arch.sysreg.readMpidrEl1())\n  \
         arch.mmio.write64(word1.add(32, saturate), arch.cpu.index())\n  \
         if arch.smp.coreOnline(index):\n    \
           arch.mmio.write64(word1.add(40, saturate), 1)\n  \
         else:\n    \
           arch.mmio.write64(word1.add(40, saturate), 2)\n\n\
         fn mailWord[arch](box: uint64, k: uint64) -> uint64:\n  \
         return arch.mmio.read64(box.add(k.mul(8, saturate), saturate))\n\n\
         fn wrong[log](i: uint64, field: str) -> bool:\n  \
         print(\"core \" + i.text() + \" \" + field)\n  \
         return false\n\n\
         fn checkMailbox[log, arch](i: uint64, box: uint64) -> bool:\n  \
         let ok = true\n  \
         if mailWord(box, 0) != i:\n    \
           now ok = wrong(i, \"index\")\n  \
         if mailWord(box, 1) != i.add(0x5eed_0000, saturate):\n    \
           now ok = wrong(i, \"word0\")\n  \
         if mailWord(box, 2) != box:\n    \
           now ok = wrong(i, \"word1\")\n  \
         mpidr = mailWord(box, 3)\n  \
         if mpidr.bitAnd(0xff_00ff_ffff) != i or mpidr == arch.sysreg.readMpidrEl1():\n    \
           now ok = wrong(i, \"MPIDR \" + mpidr.text())\n  \
         if mailWord(box, 4) != i:\n    \
           now ok = wrong(i, \"cpu index\")\n  \
         if mailWord(box, 5) != 2:\n    \
           now ok = wrong(i, \"online during osCore\")\n  \
         print(\"core \" + i.text() + \" ran osCore on MPIDR \" + mpidr.text())\n  \
         return ok\n\n\
         pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         osTables()\n  \
         boxes = {OS_CORE_MAILBOX}\n  \
         let ok = true\n  \
         let i: uint64 = 1\n  \
         while i < {cores}:\n    \
           box = boxes.add(i.mul(64, saturate), saturate)\n    \
           r = arch.smp.startCore(i, i, i.add(0x5eed_0000, saturate), box)\n    \
           if r != 0:\n      \
             now ok = wrong(i, \"start \" + r.text())\n    \
           elif not waitOnline(i):\n      \
             now ok = wrong(i, \"offline\")\n    \
           elif not checkMailbox(i, box):\n      \
             now ok = false\n    \
           now i = i + 1\n  \
         if ok:\n    \
           print(\"osCore mailbox ok\")\n  \
         return 0\n"
    )
}

/// At `-smp 2` and `-smp 4`, entered at EL1 and at EL2, the program's own
/// `osCore` runs on each started core with its index and both words. Its
/// `MPIDR_EL1` has target `i`'s affinity and is not the boot core's, so it
/// ran on the core that `startCore` started; `arch.cpu.index()` there is
/// `i`; and the core is not online yet while `osCore` runs.
#[test]
fn os_core_receives_its_index_and_both_words_on_the_started_core() {
    let images: Vec<(u32, PathBuf)> = [2, 4]
        .into_iter()
        .map(|cores| {
            (cores, build(&format!("os-core-mailbox-{cores}"), &os_core_mailbox_program(cores), DEV))
        })
        .collect();
    if !qemu_wanted() {
        return;
    }
    for (cores, image) in &images {
        let mut expected = String::new();
        for i in 1..*cores {
            expected += &format!("core {i} ran osCore on MPIDR {}\n", 0x8000_0000u64 + u64::from(i));
        }
        expected += "osCore mailbox ok\nbare-metal: exit 0";
        for machine in [GIC_V3, SMP_EL2] {
            let (output, exited) = run_qemu(image, machine, *cores, Duration::from_secs(20));
            assert!(exited, "qemu-system-aarch64 did not exit within 20s; output so far:\n{output}");
            assert!(
                output.contains(&expected),
                "-smp {cores} on {machine}: unexpected QEMU output:\n{output}"
            );
        }
    }
}

/// Per-core ticks. Each started core's `osCore` arms its own virtual timer
/// for 10 ms, and its `onIrq` takes the tick on that core: it rearms, calls
/// `arch.preempt.request()`, which writes the calling core's block, then
/// stores that core's `arch.preempt.count()` and `MPIDR_EL1` in a mailbox
/// by `arch.cpu.index()`. `word0` is the core's redistributor frame and
/// `word1` the timer's PPI (27); the boot core starts the GIC distributor
/// only, and never arms its own timer.
const OS_CORE_TICK: &str = "fn tickBox[irq, arch](index: uint64) -> uint64:\n  \
    return arch.mmu.tables().add(8192, saturate).add(index.mul(64, saturate), saturate)\n\n\
    fn tickWord[arch](index: uint64, k: uint64) -> uint64:\n  \
    return arch.mmio.read64(arch.mmu.tables().add(8192, saturate).add(index.mul(64, saturate), saturate).add(k, saturate))\n\n\
    pub fn onIrq[irq, arch](frame: uint64):\n  \
    id = arch.sysreg.readIccIar1El1().bitAnd(0xff_ffff)\n  \
    if id == 27:\n    \
      arch.sysreg.writeCntvTvalEl0(arch.sysreg.readCntfrqEl0() / 100)\n    \
      arch.preempt.request()\n    \
      box = tickBox(arch.cpu.index())\n    \
      arch.mmio.write64(box, arch.preempt.count())\n    \
      arch.mmio.write64(box.add(8, saturate), arch.sysreg.readMpidrEl1())\n    \
      arch.sysreg.writeIccEoir1El1(id)\n  \
    elif id < 1020:\n    \
      arch.panicRegs(\"unexpected irq {}\", id)\n\n\
    pub fn osCore[irq, arch](index: uint64, word0: uint64, word1: uint64):\n  \
    sgi = word0.add(0x1_0000, saturate)\n  \
    one: uint32 = 1\n  \
    bit = one.shiftLeft(word1.to(uint32, saturate), wrap)\n  \
    arch.mmio.write32(sgi.add(0x80, saturate), bit)\n  \
    arch.mmio.write32(sgi.add(0x100, saturate), bit)\n  \
    arch.sysreg.writeIccPmrEl1(0xff)\n  \
    arch.sysreg.writeIccIgrpen1El1(1)\n  \
    arch.sysreg.writeCntvTvalEl0(arch.sysreg.readCntfrqEl0() / 100)\n  \
    arch.sysreg.writeCntvCtlEl0(1)\n\n\
    fn startDistributor[arch]():\n  \
    gicd_ctlr: uint64 = 0x0800_0000\n  \
    arch.mmio.write32(gicd_ctlr, 0x12)\n  \
    let busy = arch.mmio.read32(gicd_ctlr).bitAnd(0x8000_0000)\n  \
    while busy != 0:\n    \
      now busy = arch.mmio.read32(gicd_ctlr).bitAnd(0x8000_0000)\n\n\
    fn ticksRise[log, arch](i: uint64) -> bool:\n  \
    freq = arch.sysreg.readCntfrqEl0()\n  \
    start = arch.sysreg.readCntvctEl0()\n  \
    let first: uint64 = 0\n  \
    while first == 0 and arch.sysreg.readCntvctEl0().sub(start, saturate) < freq:\n    \
      now first = tickWord(i, 0)\n  \
    let last = first\n  \
    while last < first.add(5, saturate) and arch.sysreg.readCntvctEl0().sub(start, saturate) < freq.mul(2, saturate):\n    \
      now last = tickWord(i, 0)\n  \
    mpidr = tickWord(i, 8)\n  \
    if first == 0 or last < first.add(5, saturate):\n    \
      print(\"core \" + i.text() + \" ticks \" + first.text() + \" then \" + last.text())\n    \
      return false\n  \
    if mpidr.bitAnd(0xff_00ff_ffff) != i:\n    \
      print(\"core \" + i.text() + \" tick on MPIDR \" + mpidr.text())\n    \
      return false\n  \
    return true\n\n";

/// [OS_CORE_TICK]'s `osMain` for `cores` QEMU CPUs.
fn os_core_tick_program(cores: u32) -> String {
    format!(
        "{SMP_PRELUDE}{OS_CORE_TICK}pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         osTables()\n  \
         startDistributor()\n  \
         let i: uint64 = 1\n  \
         while i < {cores}:\n    \
           frame = i.mul(0x2_0000, saturate).add(0x080a_0000, saturate)\n    \
           r = arch.smp.startCore(i, i, frame, 27)\n    \
           if r != 0 or not waitOnline(i):\n      \
             print(\"core \" + i.text() + \" not online\")\n      \
             return 1\n    \
           now i = i + 1\n  \
         now i = 1\n  \
         while i < {cores}:\n    \
           if ticksRise(i):\n      \
             print(\"core \" + i.text() + \" ticks rose\")\n    \
           now i = i + 1\n  \
         print(\"boot core count \" + arch.preempt.count().text())\n  \
         return 0\n"
    )
}

/// At `-smp 2` and `-smp 4`, entered at EL1 and at EL2, each started core's
/// count of preemption requests rises by at least 5 within 2 s, from its
/// own ticks ([OS_CORE_TICK]), on that core (its MPIDR), once its entry
/// unmasks IRQs after `osCore`. The boot core's count stays 0, so
/// `arch.preempt.request()` wrote the calling core's block.
#[test]
fn os_core_arms_its_own_timer_and_its_ticks_count_on_that_core() {
    let images: Vec<(u32, PathBuf)> = [2, 4]
        .into_iter()
        .map(|cores| (cores, build(&format!("os-core-tick-{cores}"), &os_core_tick_program(cores), DEV)))
        .collect();
    if !qemu_wanted() {
        return;
    }
    for (cores, image) in &images {
        let mut expected = String::new();
        for i in 1..*cores {
            expected += &format!("core {i} ticks rose\n");
        }
        expected += "boot core count 0\nbare-metal: exit 0";
        for machine in [GIC_V3, SMP_EL2] {
            let (output, exited) = run_qemu(image, machine, *cores, Duration::from_secs(30));
            assert!(exited, "qemu-system-aarch64 did not exit within 30s; output so far:\n{output}");
            assert!(
                output.contains(&expected),
                "-smp {cores} on {machine}: unexpected QEMU output:\n{output}"
            );
        }
    }
}

/// A fault in the program's `osCore` reaches its `onSync` on the started
/// core's own exception stack. At `-smp 2`, entered at EL1 and at EL2, core
/// 1's `osCore` reads `word0`, [UNMAPPED]. `onSync` prints
/// `arch.cpu.index()`, its frame, the `exception_stack_top` of the block
/// that `startCore` placed 64-aligned right above the frame's stack, and
/// FAR. The frame is that top less the 272-byte exception frame, and lies
/// outside the boot core's exception stack, whose top `osMain` prints first
/// ([BOOT_BLOCK]; the Rust lsc's test read it from the ELF's symbols).
#[test]
fn os_core_a_fault_reaches_on_sync_on_the_started_cores_exception_stack() {
    let source = format!(
        "{SMP_PRELUDE}{BOOT_BLOCK}pub fn onSync[irq, arch](frame: uint64, esr: uint64, elr: uint64, far: uint64):\n  \
         top = frame.add(272, saturate)\n  \
         block = top.add(63, saturate).bitAnd(0xffff_ffff_ffff_ffc0)\n  \
         arch.panicRegs(\"osCore fault on core {{}} frame={{}} top={{}} FAR={{}}\", arch.cpu.index(), frame, arch.mmio.read64(block.add(48, saturate)), far)\n\n\
         pub fn osCore[irq, arch]({OS_CORE_PARAMS}):\n  \
         never = arch.mmio.read64(word0)\n\n\
         pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         boot = bootBlock()\n  \
         if boot == 0:\n    \
           print(\"no boot block\")\n    \
           return 1\n  \
         print(\"boot exception stack top \" + arch.mmio.read64(boot.add(48, saturate)).text())\n  \
         osTables()\n  \
         print(\"starting core 1\")\n  \
         r = arch.smp.startCore(1, 1, {UNMAPPED}, 0)\n  \
         if r != 0:\n    \
           return r\n  \
         let spins = 0\n  \
         while not arch.smp.coreOnline(1):\n    \
           now spins = spins.add(1, saturate)\n  \
         return spins\n"
    );
    let image = build("os-core-fault", &source, DEV);
    if !qemu_wanted() {
        return;
    }
    let hex = |text: &str| u64::from_str_radix(text.get(..16).unwrap_or(""), 16);
    for machine in [GIC_V3, SMP_EL2] {
        let (output, exited) = run_qemu(&image, machine, 2, Duration::from_secs(20));
        assert!(exited, "qemu-system-aarch64 did not exit within 20s; output so far:\n{output}");
        let boot_top = console_number(&output, "boot exception stack top ");
        let boot_stack = boot_top.saturating_sub(16384)..=boot_top;
        let line = "starting core 1\nbare-metal: panic osCore fault on core 0x0000000000000001 frame=0x";
        let at =
            output.find(line).unwrap_or_else(|| panic!("{machine}: no {line:?} in:\n{output}")) + line.len();
        let frame = hex(&output[at..]).unwrap_or_else(|_| panic!("{machine}: {output}"));
        let rest = output[at + 16..].strip_prefix(" top=0x").unwrap_or_else(|| panic!("{machine}: {output}"));
        let top = hex(rest).unwrap_or_else(|_| panic!("{machine}: {output}"));
        assert!(
            rest[16..].starts_with(&format!(" {UNMAPPED_FAR}\nbare-metal: exit 101")),
            "{machine}: unexpected QEMU output:\n{output}"
        );
        assert_eq!(
            top,
            frame + EXCEPTION_FRAME,
            "{machine}: frame {frame:#x} is not at its block's exception_stack_top"
        );
        assert!(
            !boot_stack.contains(&frame) && !boot_stack.contains(&top),
            "{machine}: frame {frame:#x} is on the boot core's exception stack, {boot_stack:x?}"
        );
    }
}

/// The freed-block race. Core 1's `osCore` watches `lscbare_cpus[2]`, whose
/// address the boot core finds with [CORE_SLOT] and leaves in the mailbox
/// (`word1`) at 48 (the Rust lsc's test had it from an LLVM hook), and
/// `coreOnline(2)`, while the boot core calls `startCore(1, 2)`, ALREADY_ON
/// (-4) each time, at least 2,000 times, and until core 1 has read index
/// 2's hold. It counts reads of the hold (1), of any other nonzero entry, a
/// block pointer, and of `coreOnline(2)` true, until the boot core sets the
/// mailbox's done word.
fn os_core_race_program() -> String {
    format!(
        "{SMP_PRELUDE}{CORE_SLOT}pub fn osCore[irq, arch]({OS_CORE_PARAMS}):\n  \
         let held: uint64 = 0\n  \
         let published: uint64 = 0\n  \
         let online: uint64 = 0\n  \
         let reads: uint64 = 0\n  \
         arch.mmio.write64(word1, 1)\n  \
         let watched: uint64 = 0\n  \
         while watched == 0:\n    \
           now watched = arch.mmio.read64(word1.add(48, saturate))\n  \
         while arch.mmio.read64(word1.add(8, saturate)) == 0:\n    \
           entry = arch.mmio.read64(watched)\n    \
           if entry == 1:\n      \
             now held = held.add(1, saturate)\n      \
             arch.mmio.write64(word1.add(16, saturate), held)\n    \
           elif entry != 0:\n      \
             now published = published.add(1, saturate)\n      \
             arch.mmio.write64(word1.add(24, saturate), published)\n    \
           if arch.smp.coreOnline(2):\n      \
             now online = online.add(1, saturate)\n      \
             arch.mmio.write64(word1.add(32, saturate), online)\n    \
           now reads = reads.add(1, saturate)\n  \
         arch.mmio.write64(word1.add(40, saturate), reads)\n\n\
         pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         osTables()\n  \
         box = {OS_CORE_MAILBOX}\n  \
         if arch.smp.startCore(1, 1, box, box) != 0:\n    \
           print(\"core 1 did not start\")\n    \
           return 1\n  \
         slot = coreSlot(1, box, box)\n  \
         if slot == 0:\n    \
           print(\"lscbare_cpus not found\")\n    \
           return 1\n  \
         arch.mmio.write64(box.add(48, saturate), slot.add(8, saturate))\n  \
         freq = arch.sysreg.readCntfrqEl0()\n  \
         start = arch.sysreg.readCntvctEl0()\n  \
         let spins = 0\n  \
         while arch.mmio.read64(box) == 0 and arch.sysreg.readCntvctEl0().sub(start, saturate) < freq:\n    \
           now spins = spins.add(1, saturate)\n  \
         if arch.mmio.read64(box) == 0:\n    \
           print(\"osCore did not run\")\n    \
           return 1\n  \
         let attempts = 0\n  \
         let alreadyOn = 0\n  \
         while attempts < 2000 or (arch.mmio.read64(box.add(16, saturate)) == 0 and attempts < 100000):\n    \
           if arch.smp.startCore(1, 2, 0, 0) == -4:\n      \
             now alreadyOn = alreadyOn.add(1, saturate)\n    \
           now attempts = attempts.add(1, saturate)\n  \
         arch.mmio.write64(box.add(8, saturate), 1)\n  \
         if waitOnline(1):\n    \
           print(\"core 1 online\")\n  \
         print(\"attempts \" + attempts.text() + \", already on \" + alreadyOn.text())\n  \
         print(\"held \" + arch.mmio.read64(box.add(16, saturate)).text())\n  \
         print(\"block pointers \" + arch.mmio.read64(box.add(24, saturate)).text())\n  \
         print(\"coreOnline true \" + arch.mmio.read64(box.add(32, saturate)).text())\n  \
         print(\"reads \" + arch.mmio.read64(box.add(40, saturate)).text())\n  \
         return 0\n"
    )
}

/// `startCore` holds the index with a sentinel during `CPU_ON` and
/// publishes the block only once no path frees it. At `-smp 2`,
/// [os_core_race_program]'s observer on core 1 reads index 2's hold during
/// the attempts, never a block pointer, and `coreOnline(2)` is never true;
/// nothing faults, every attempt is -4, and core 1 comes online once the
/// boot core lets its `osCore` return.
#[test]
fn os_core_race_a_refused_start_never_publishes_its_block() {
    let image = build("os-core-race", &os_core_race_program(), DEV);
    if !qemu_wanted() {
        return;
    }
    for machine in [GIC_V3, SMP_EL2] {
        let (output, exited) = run_qemu(&image, machine, 2, Duration::from_secs(30));
        assert!(exited, "qemu-system-aarch64 did not exit within 30s; output so far:\n{output}");
        assert_eq!(
            console_number(&output, "block pointers "),
            0,
            "{machine}: index 2's freed block was published"
        );
        assert_eq!(console_number(&output, "coreOnline true "), 0, "{machine}: coreOnline(2) was true");
        assert!(
            console_number(&output, "held ") > 0,
            "{machine}: the observer never read index 2's hold:\n{output}"
        );
        assert!(console_number(&output, "reads ") > 0, "{machine}: {output}");
        let attempts = output.lines().find_map(|line| line.strip_prefix("attempts ")).unwrap_or("");
        let (count, already_on) = attempts.split_once(", already on ").unwrap_or_else(|| panic!("{output}"));
        assert_eq!(count, already_on, "{machine}: an attempt other than ALREADY_ON:\n{output}");
        assert!(
            output.contains("core 1 online\n") && output.contains("bare-metal: exit 0"),
            "{machine}: unexpected QEMU output:\n{output}"
        );
    }
}

/// The sentinel's own logic, deterministic where the race above is timed.
/// Once core 1 is online, `osMain` stores the hold (1) in `lscbare_cpus[5]`,
/// four words past core 1's entry, which [CORE_SLOT] finds (the Rust lsc's
/// test stored it in an LLVM hook). `coreOnline(5)` is then false and loads
/// nothing through the entry (a load of its `online` word would fault on an
/// unaligned address), and `startCore` refuses index 5 as in use.
#[test]
fn os_core_race_a_held_index_is_offline_and_in_use() {
    let source = format!(
        "{SMP_PRELUDE}{CORE_SLOT}pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
         osTables()\n  \
         if arch.smp.startCore(1, 1, 0x5eed_0001, 0x5eed_0002) != 0 or not waitOnline(1):\n    \
           print(\"core 1 not online\")\n    \
           return 1\n  \
         slot = coreSlot(1, 0x5eed_0001, 0x5eed_0002)\n  \
         if slot == 0:\n    \
           print(\"lscbare_cpus not found\")\n    \
           return 1\n  \
         arch.mmio.write64(slot.add(32, saturate), 1)\n  \
         if not arch.smp.coreOnline(5):\n    \
           print(\"core 5 offline\")\n  \
         print(\"returned \" + arch.smp.startCore(1, 5, 0, 0).text())\n  \
         return 0\n"
    );
    let image = build("os-core-sentinel", &source, DEV);
    if !qemu_wanted() {
        return;
    }
    let (output, exited) = run_qemu(&image, GIC_V3, 2, Duration::from_secs(20));
    assert!(exited, "qemu-system-aarch64 did not exit within 20s; output so far:\n{output}");
    assert!(
        output.contains(
            "core 5 offline\nbare-metal: panic startCore: index 0x0000000000000005 is already in use\nbare-metal: exit 101"
        ),
        "unexpected QEMU output:\n{output}"
    );
}

/// [panic_owner_lets_one_of_two_cores_end_the_run]'s `osCore`: it stores 1
/// into the mailbox (`word0`, ready), waits for its next word (go), then
/// reads [UNMAPPED]: with no `onSync`, that panics as vector 0.
const PANIC_OWNER_OS_CORE: &str = "pub fn osCore[irq, arch](index: uint64, word0: uint64, word1: uint64):\n  \
    arch.mmio.write64(word0, 1)\n  \
    let spins: uint64 = 0\n  \
    while arch.mmio.read64(word0.add(8, saturate)) == 0:\n    \
      now spins = spins.add(1, saturate)\n  \
    fault = arch.mmio.read64(0x80_0000_0000)\n\n";

/// The addresses of the boot stub's `panic_owner_park`: `msr daifset,
/// #0xf`, then `wfi` and a `b` back to it, found in the Image's bytes,
/// where the Rust lsc's test read the ELF's symbols. The Image's byte 0 is
/// at [IMAGE_START].
fn panic_owner_park(image: &[u8]) -> std::ops::Range<u64> {
    let park = [0xd503_4fdf_u32, 0xd503_207f, 0x17ff_ffff];
    let found: Vec<usize> = (0..image.len().saturating_sub(11))
        .step_by(4)
        .filter(|&at| park.iter().enumerate().all(|(k, word)| u32le(image, at + 4 * k) == *word))
        .collect();
    assert_eq!(found.len(), 1, "one `msr daifset, #0xf; wfi; b .-4` in the Image, at {found:x?}");
    let at = IMAGE_START + found[0] as u64;
    at..at + 12
}

/// `text` with each `0x` and 16 hex digits after it as `0x…`.
fn a7_hex_blind(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("0x") {
        out.push_str(&rest[..at + 2]);
        rest = &rest[at + 2..];
        if rest.len() >= 16 && rest.as_bytes()[..16].iter().all(u8::is_ascii_hexdigit) {
            out.push('…');
            rest = &rest[16..];
        }
    }
    out + rest
}

/// The most runs of `panic` and of `fault` that
/// [panic_owner_lets_one_of_two_cores_end_the_run] makes while it has not
/// seen the two cores overlap: about a second each.
const PANIC_OWNER_MAX_RUNS: usize = 60;

/// When both cores of `-smp 2` end the run at once, one prints its ending
/// and powers off, and the other prints nothing and parks in the boot
/// stub's `panic_owner`. Core 1 faults in [PANIC_OWNER_OS_CORE] as soon as
/// it sees the go word. The boot core stores that word, then at once:
/// - `panic`: `arch.panicRegs`;
/// - `fault`: reads [UNMAPPED] under the stub's own vectors, so
///   `exception_panic` prints its line before `panic` prints its own;
/// - `exit`: returns 0, to the stub's exit line.
///
/// Each runs 6 times, entered at EL1 and at EL2 in turn, with QMP and
/// `-no-shutdown`. The console must be exactly one core's ending. When the
/// power-off stops the machine, the core that did not print is at
/// `panic_owner`'s park ([panic_owner_park]; QMP `info registers`) in at
/// least one run of `panic` and of `fault`, which shows that the two did
/// overlap; those two run on past 6, up to [PANIC_OWNER_MAX_RUNS], until
/// one run shows it. `exit` only counts it: core 1's panic usually powers
/// off while the boot core is still on its way out of `osMain`.
#[test]
fn panic_owner_lets_one_of_two_cores_end_the_run() {
    let core1 = "bare-metal: panic vector 0 ESR=0x… ELR=0x… FAR=0x…\nbare-metal: exit 101\n";
    let cases = [
        (
            "panic",
            "arch.panicRegs(\"boot core panics\")\n",
            "bare-metal: panic boot core panics\nbare-metal: exit 101\n",
        ),
        (
            "fault",
            "fault = arch.mmio.read64(0x80_0000_0000)\n  return 0\n",
            "bare-metal: exception esr=0x… elr=0x… far=0x…\nbare-metal: panic unexpected exception\nbare-metal: exit 101\n",
        ),
        ("exit", "return 0\n", "bare-metal: exit 0\n"),
    ];
    let images: Vec<(PathBuf, std::ops::Range<u64>)> = cases
        .iter()
        .map(|(name, end, _)| {
            let source = format!(
                "{SMP_PRELUDE}{PANIC_OWNER_OS_CORE}fn ready[arch](sync: uint64) -> bool:\n  \
                 freq = arch.sysreg.readCntfrqEl0()\n  \
                 start = arch.sysreg.readCntvctEl0()\n  \
                 while arch.sysreg.readCntvctEl0().sub(start, saturate) < freq:\n    \
                   if arch.mmio.read64(sync) == 1:\n      \
                     return true\n  \
                 return false\n\n\
                 pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
                 sync = {OS_CORE_MAILBOX}\n  \
                 osTables()\n  \
                 r = arch.smp.startCore(1, 1, sync, 0)\n  \
                 if r != 0 or not ready(sync):\n    \
                   print(\"core 1 not ready: \" + r.text())\n    \
                   return 1\n  \
                 arch.mmio.write64(sync.add(8, saturate), 1)\n  \
                 {end}"
            );
            let image = build(&format!("panic-owner-{name}"), &source, DEV);
            let parked = panic_owner_park(&std::fs::read(&image).unwrap());
            (image, parked)
        })
        .collect();
    if !qemu_wanted() {
        return;
    }
    for ((name, _, boot_core), (image, parked)) in cases.iter().zip(&images) {
        let (mut runs, mut won, mut overlapped) = (0, [0; 2], 0);
        while runs < 6 || (*name != "exit" && overlapped == 0 && runs < PANIC_OWNER_MAX_RUNS) {
            let run = runs;
            runs += 1;
            let machine = if run % 2 == 0 { GIC_V3 } else { SMP_EL2 };
            let console = dir().join(format!("panic-owner-{name}-{run}.txt"));
            let (output, replies) = smp_qemu_after_power_off(image, machine, 2, &console, |_| {
                vec![("info registers".to_string(), 0), ("info registers".to_string(), 1)]
            });
            let ending = a7_hex_blind(&output);
            let winner = if ending == *boot_core {
                0
            } else if ending == core1 {
                1
            } else {
                panic!("{name}, run {run} on {machine}: not one core's ending:\n{output}");
            };
            won[winner] += 1;
            let loser = replies.get(1 - winner).map_or("", String::as_str);
            let pc_at = loser.find(" PC=").unwrap_or_else(|| panic!("no PC in:\n{loser}")) + 4;
            let pc = u64::from_str_radix(loser.get(pc_at..pc_at + 16).unwrap_or(""), 16)
                .unwrap_or_else(|_| panic!("no PC value in:\n{loser}"));
            if parked.contains(&pc) {
                overlapped += 1;
            }
            println!(
                "{name}, run {run} on {machine}: core {winner} ended the run, core {} at {pc:#x}:\n{output}",
                1 - winner
            );
        }
        println!(
            "{name}: the boot core won {}, core 1 {}; the other core parked in panic_owner in {overlapped} of {runs}",
            won[0], won[1]
        );
        if *name != "exit" {
            assert!(
                overlapped > 0,
                "{name}: in none of {runs} runs was the other core parked in panic_owner, {parked:#x?}"
            );
        }
    }
}

// MMIO, barriers and DMA.

/// A program that calls the 8- and 16-bit accessors and the five barriers
/// passes `lsc check`, and its native and node builds are refused.
#[test]
fn mmio_8_16_and_barriers_are_refused_on_native_and_node() {
    let source = "fn probe[arch](addr: uint64) -> uint64:\n  \
        arch.mmio.write8(addr, 1)\n  \
        arch.mmio.write16(addr, 2)\n  \
        arch.barrier.ishst()\n  \
        arch.barrier.ishld()\n  \
        arch.barrier.ish()\n  \
        arch.barrier.oshst()\n  \
        arch.barrier.oshld()\n  \
        b = arch.mmio.read8(addr)\n  \
        h = arch.mmio.read16(addr)\n  \
        return b.to(uint64, saturate).max(h.to(uint64, saturate))\n\n\
        fn main(): pass\n";
    refused_on_native_and_node(&workspace("mmio-816-on-hosted", &[("main.lsc", source)]), ARCH_ON_HOSTED);
}

/// `[irq]` code may call the 8- and 16-bit accessors and the five barriers.
/// The Rust lsc's test read their inline assembly in `onIrq`'s IR; here
/// the build of such an `onIrq` must pass, the walk of what `[irq]` code
/// reaches included.
#[test]
fn mmio_8_16_and_barriers_are_allowed_in_irq_code() {
    let source = "pub fn onIrq[irq, arch](frame: uint64):\n  \
        b = arch.mmio.read8(0x0900_0018)\n  \
        arch.mmio.write8(0x0900_0000, b)\n  \
        h = arch.mmio.read16(0x0900_0018)\n  \
        arch.mmio.write16(0x0900_0000, h)\n  \
        arch.barrier.ishst()\n  \
        arch.barrier.ishld()\n  \
        arch.barrier.ish()\n  \
        arch.barrier.oshst()\n  \
        arch.barrier.oshld()\n\n\
        pub fn osMain[arch](deviceTree: int) -> int:\n  \
          return 0\n";
    build("mmio-816-in-irq", source, Flags::default());
}

/// On QEMU `virt`:
/// 1. `write8` writes each byte of `mmio8\n` to the PL011's `DR`, polling
///    `FR` (bit 5, TXFF) with `read16`;
/// 2. a RAM round trip in the OS tables, which the stub zeroes: `write8`
///    0x11 at +0 and 0x22 at +1, `write16` 0x4433 at +2, `arch.barrier.ish()`,
///    then `read32` at +0 is 0x44332211, `read8` at +1 is 0x22 and `read16`
///    at +2 is 0x4433.
#[test]
fn mmio_8_and_16_bit_accessors_under_qemu() {
    let source = "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
        fr: uint64 = 0x0900_0018\n  \
        dr: uint64 = 0x0900_0000\n  \
        for b in [109, 109, 105, 111, 56, 10]:\n    \
          let full = arch.mmio.read16(fr).bitAnd(32)\n    \
          while full != 0:\n      \
            now full = arch.mmio.read16(fr).bitAnd(32)\n    \
          arch.mmio.write8(dr, b.to(uint8, saturate))\n  \
        t = arch.mmu.tables()\n  \
        arch.mmio.write8(t, 0x11)\n  \
        arch.mmio.write8(t.add(1, saturate), 0x22)\n  \
        arch.mmio.write16(t.add(2, saturate), 0x4433)\n  \
        arch.barrier.ish()\n  \
        let ok = arch.mmio.read32(t) == 0x4433_2211\n  \
        if arch.mmio.read8(t.add(1, saturate)) != 0x22:\n    \
          now ok = false\n  \
        if arch.mmio.read16(t.add(2, saturate)) != 0x4433:\n    \
          now ok = false\n  \
        if ok:\n    \
          print(\"mmio816 ok\")\n  \
        return 0\n";
    boots_to("mmio-816", source, DEV, "mmio8\nmmio816 ok\nbare-metal: exit 0");
}

/// A program that calls the twelve `arch.dma` operations passes `lsc
/// check`, and its native and node builds are refused.
#[test]
fn dma_operations_are_refused_on_native_and_node() {
    let source = "fn probe[arch](bytes: uint64) -> uint64:\n  \
        a = arch.dma.reserve(bytes)\n  \
        arch.dma.write8(a, 1)\n  \
        arch.dma.write16(a, 2)\n  \
        arch.dma.write32(a, 3)\n  \
        arch.dma.write64(a, 4)\n  \
        arch.dma.copyOut(a, \"ab\".bytes())\n  \
        b = arch.dma.copyIn(a, 2)\n  \
        v8 = arch.dma.read8(a)\n  \
        v16 = arch.dma.read16(a)\n  \
        v32 = arch.dma.read32(a)\n  \
        v64 = arch.dma.read64(a)\n  \
        return arch.dma.size().max(v64).max(uint64(v32)).max(uint64(v16)).max(uint64(v8))\
        .max(b.length().to(uint64, saturate))\n\n\
        fn main(): pass\n";
    refused_on_native_and_node(&workspace("dma-on-hosted", &[("main.lsc", source)]), ARCH_ON_HOSTED);
}

/// `[irq]` code may call `arch.dma.size()` and the eight accessors, each a
/// check and one access that call nothing but the panics. The Rust lsc's
/// test read `onIrq`'s IR and its calls; here the build of such an `onIrq`
/// must pass, the walk of what `[irq]` code reaches included.
#[test]
fn dma_accessors_are_allowed_in_irq_code() {
    let source = "pub fn onIrq[irq, arch](frame: uint64):\n  \
        s = arch.dma.size()\n  \
        b = arch.dma.read8(frame)\n  \
        arch.dma.write8(frame, b)\n  \
        h = arch.dma.read16(frame)\n  \
        arch.dma.write16(frame, h)\n  \
        w = arch.dma.read32(frame)\n  \
        arch.dma.write32(frame, w)\n  \
        d = arch.dma.read64(frame)\n  \
        arch.dma.write64(frame, d.max(s))\n\n\
        pub fn osMain[arch](deviceTree: int) -> int:\n  \
          return 0\n";
    build("dma-in-irq", source, Flags::default());
}

/// `osMain` of [dma_runs_round_trip_and_copy_under_qemu].
const DMA_OK: &str = "fn pattern(n: int in 0..1514, seed: int in 0..255) -> Bytes:
  mut out = Bytes.withCapacity(n)
  let i = 0
  while i < n:
    now out.push(i.mul(7, saturate).add(seed, saturate).to(uint8, wrap))
    now i = i.add(1, saturate)
  out

pub fn osMain[log, arch](deviceTree: int) -> int:
  a = arch.dma.reserve(100)
  b = arch.dma.reserve(5000)
  print(\"runs \" + a.text() + \" \" + b.text())
  let ok = a % 4096 == 0 and b % 4096 == 0 and b == a.add(4096, saturate)
  if a < arch.image.start() or b.add(8192, saturate) > a.add(arch.dma.size(), saturate):
    now ok = false
  if a.add(arch.dma.size(), saturate) > arch.image.end():
    now ok = false
  let i: uint64 = 0
  while i < 12288:
    if arch.dma.read64(a.add(i, saturate)) != 0:
      now ok = false
    now i = i + 8
  arch.dma.write8(b, 0x5a)
  arch.dma.write16(b.add(2, saturate), 0xbeef)
  arch.dma.write32(b.add(4, saturate), 0xdead_beef)
  arch.dma.write64(b.add(8, saturate), 0x0123_4567_89ab_cdef)
  if arch.dma.read8(b) != 0x5a:
    now ok = false
  if arch.dma.read16(b.add(2, saturate)) != 0xbeef:
    now ok = false
  if arch.dma.read32(b.add(4, saturate)) != 0xdead_beef:
    now ok = false
  if arch.dma.read64(b.add(8, saturate)) != 0x0123_4567_89ab_cdef:
    now ok = false
  if arch.dma.read64(b) != 0xdead_beef_beef_005a:
    now ok = false
  frame = pattern(1514, 3)
  at = b.add(64, saturate)
  arch.dma.copyOut(at, frame)
  got = arch.dma.copyIn(at, 1514)
  if got.length() != 1514 or got != frame:
    now ok = false
  if (got.get(1512) ?: 0) != 91 or (got.get(1513) ?: 0) != 98:
    now ok = false
  if arch.dma.read8(at.add(1514, saturate)) != 0:
    now ok = false
  let k: uint64 = 256
  for length in [1, 7, 9]:
    n = length.max(0).min(1514)
    part = pattern(n, 101)
    to = a.add(k, saturate)
    arch.dma.copyOut(to, part)
    back = arch.dma.copyIn(to, n)
    if back != part:
      now ok = false
    if arch.dma.read8(to.add(uint64(n), saturate)) != 0:
      now ok = false
    now k = k.add(64, saturate)
  if ok:
    print(\"dma ok\")
  return 0
";

/// On QEMU `virt`:
/// 1. `reserve(100)` and then `reserve(5000)` give two runs, 4 KiB-aligned
///    and 4,096 bytes apart, inside the pool and the image, and all 12,288
///    reserved bytes read as zero. The first run is the pool's start, which
///    lies in the image's zeroed `.bss` (past the Image file's end) and
///    leaves the pool's 1 MiB inside the header's `image_size`; the Rust
///    lsc's test read `lscbare_os_dma` from the ELF's symbol table.
/// 2. `write8` and the `write16`/`read16`, `write32`/`read32` and
///    `write64`/`read64` round trips, and a `read64` over all four writes.
/// 3. `copyOut` of a 1,514-byte frame and `copyIn` of the same bytes give
///    the frame back, its last 2 bytes included, and the byte after it is
///    still zero; the same for lengths 1, 7 and 9.
#[test]
fn dma_runs_round_trip_and_copy_under_qemu() {
    let image = build("dma-ok", DMA_OK, DEV);
    let bytes = std::fs::read(&image).unwrap();
    let (file, size) = (bytes.len() as u64, u64le(&bytes, 16));
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    let runs = output.lines().find_map(|line| line.strip_prefix("runs ")).unwrap_or("");
    let (a, b) = runs.split_once(' ').unwrap_or_else(|| panic!("no `runs` line in:\n{output}"));
    let pool: u64 = a.parse().unwrap_or_else(|_| panic!("runs {runs:?} in:\n{output}"));
    let expected = format!("runs {pool} {b}\ndma ok\nbare-metal: exit 0");
    assert!(output.contains(&expected) && b == (pool + 4096).to_string(), "expected {expected:?}:\n{output}");
    let offset = pool.checked_sub(IMAGE_START).unwrap_or_else(|| panic!("the pool at {pool:#x}"));
    assert!(offset >= file, "the pool at {pool:#x} is in the Image file's {file} bytes, not its .bss");
    assert!(offset + 1_048_576 <= size, "the pool at {pool:#x} ends past image_size {size:#x}");
}

/// Each refusal is lsc's own panic, whose line names the operation, the
/// address or the bytes asked, and the length, then exit 101. One boot
/// each: a misaligned `read16`; a `read32` past the reserved runs; a
/// `copyIn` that crosses its run's end into the next run; a `reserve` past
/// the pool's end; a 65th `reserve`; a `reserve` of 0 bytes; and a negative
/// `copyIn` length. Each program first reserves 100 bytes and prints the
/// run's address, so the test knows the address that the line names.
#[test]
fn dma_refusals_panic_with_the_operation_and_the_address() {
    type Line = fn(u64) -> String;
    let cases: [(&str, &str, Line); 7] = [
        ("dma-panic-misaligned", "v = arch.dma.read16(a.add(1, saturate))\n  print(v.text())\n", |a| {
            format!("arch.dma.read16: address {:#018x} is not a multiple of 2", a + 1)
        }),
        ("dma-panic-past-reserved", "v = arch.dma.read32(a.add(4096, saturate))\n  print(v.text())\n", |a| {
            format!("arch.dma.read32: address {:#018x} is outside the reserved runs", a + 4096)
        }),
        (
            "dma-panic-crosses",
            "b = arch.dma.reserve(100)\n  \
             got = arch.dma.copyIn(a.add(4000, saturate), 200)\n  \
             print(got.length().text())\n",
            |a| {
                format!(
                    "arch.dma.copyIn: address {:#018x} length 0x00000000000000c8: the bytes cross the end of their run",
                    a + 4000
                )
            },
        ),
        ("dma-panic-pool-end", "b = arch.dma.reserve(1048576)\n  print(b.text())\n", |_| {
            "arch.dma.reserve: 0x0000000000100000 bytes: past the pool's end, with 0x00000000000ff000 bytes left"
                .to_string()
        }),
        (
            "dma-panic-65th",
            "let last: uint64 = 0\n  \
             let i = 1\n  \
             while i < 64:\n    \
               now last = arch.dma.reserve(1)\n    \
               now i = i + 1\n  \
             now last = arch.dma.reserve(1)\n  \
             print(last.text())\n",
            |_| "arch.dma.reserve: 0x0000000000000001 bytes: all 64 runs are taken".to_string(),
        ),
        ("dma-panic-zero", "b = arch.dma.reserve(0)\n  print(b.text())\n", |_| {
            "arch.dma.reserve: 0x0000000000000000 bytes: a run needs at least one byte".to_string()
        }),
        ("dma-panic-negative", "got = arch.dma.copyIn(a, -1)\n  print(got.length().text())\n", |a| {
            format!("arch.dma.copyIn: address {a:#018x} length 0xffffffffffffffff: the length is negative")
        }),
    ];
    let images: Vec<PathBuf> = cases
        .iter()
        .map(|(name, body, _)| {
            let source = format!(
                "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
                 a = arch.dma.reserve(100)\n  \
                 print(\"run \" + a.text())\n  \
                 {body}  return 0\n"
            );
            build(name, &source, DEV)
        })
        .collect();
    if !qemu_wanted() {
        return;
    }
    for ((name, _, line), image) in cases.iter().zip(&images) {
        let output = boot_image(image, "virt");
        let run = console_number(&output, "run ");
        let expected = format!("run {run}\nbare-metal: panic {}\nbare-metal: exit 101", line(run));
        assert!(output.contains(&expected), "{name}: expected {expected:?}:\n{output}");
    }
}

/// A program that reserves a run holds the 1 MiB pool, 4 KiB-aligned, in
/// the image's zeroed `.bss` (past the Image file's end, its first and last
/// words 0) and inside the header's `image_size`. The Rust lsc's test read
/// `lscbare_os_dma` and its section from the ELF; here the first run is the
/// pool's start.
#[test]
fn the_linked_image_names_lscbare_os_dma_in_bss() {
    let source = "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
        a = arch.dma.reserve(64)\n  \
        print(\"pool at \" + a.text())\n  \
        last = a.add(arch.dma.size(), saturate).sub(8, saturate)\n  \
        if arch.mmio.read64(a) == 0 and arch.mmio.read64(last) == 0:\n    \
          print(\"pool zeroed\")\n  \
        return 0\n";
    let image = build("os-dma-placed", source, DEV);
    let bytes = std::fs::read(&image).unwrap();
    let (file, size) = (bytes.len() as u64, u64le(&bytes, 16));
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(output.contains("pool zeroed\nbare-metal: exit 0"), "unexpected QEMU output:\n{output}");
    let pool = console_number(&output, "pool at ");
    let offset = pool.checked_sub(IMAGE_START).unwrap_or_else(|| panic!("the pool at {pool:#x}"));
    assert_eq!(pool % 4096, 0, "the pool at {pool:#x}");
    assert!(offset >= file, "the pool at {pool:#x} is in the Image file's {file} bytes, not its .bss");
    assert!(offset + 1_048_576 <= size, "the pool at {pool:#x} ends past image_size {size:#x}");
}

/// Only a call that touches the pool emits it: a program with no
/// `arch.dma` call, and one that calls only `size()`, a constant, hold no
/// pool. The Rust lsc's test read the IR and the ELF; here the Image
/// header's `image_size` shows the pool: the same program with a
/// `reserve(64)` added takes at least 1 MiB less 4 KiB more, which it could
/// not if it already held the pool.
#[test]
fn os_dma_is_emitted_only_for_a_program_that_uses_the_pool() {
    for (name, body) in [
        ("dma-pool-none", "v = arch.mmio.read32(0x0900_0018)\n  t = arch.mmu.tables()\n  "),
        ("dma-pool-size-only", "s = arch.dma.size()\n  v = arch.mmio.read32(0x0900_0018)\n  "),
    ] {
        let program = |reserve: &str| {
            format!("pub fn osMain[arch](deviceTree: int) -> int:\n  {body}{reserve}return 0\n")
        };
        let without = image_size(&build(name, &program(""), Flags::default()));
        let with = image_size(&build(
            &format!("{name}-reserved"),
            &program("a = arch.dma.reserve(64)\n  "),
            Flags::default(),
        ));
        assert!(
            with >= without + 1_048_576 - 4096,
            "{name}: image_size {without} without `reserve` and {with} with it"
        );
    }
}

// The library namespaces, services, preemption at the safe points, the
// device tree's move and the `u16Be` benchmark, from tests/freestanding_image.rs
// by the same names.

/// A program whose only `uuid` is a local or a parameter builds, since no
/// name reaches the hidden module.
#[test]
fn a_local_or_a_parameter_named_uuid_builds_as_before() {
    let local = "pub fn osMain(deviceTree: int) -> int:\n  uuid = 3\n  return uuid\n";
    let parameter = "fn make(uuid: str) -> int:\n  return uuid.length()\n\npub fn osMain(deviceTree: int) -> int:\n  return make(\"x\")\n";
    for (name, source) in [("local-uuid", local), ("parameter-uuid", parameter)] {
        let image = build_image(name, source);
        assert!(contains(&image, b"bare-metal: exit "), "{name}: no exit line in the image");
    }
}

/// `uuid.parse`, `uuid.format`, the hashes, HMAC and HKDF need nothing
/// this build lacks, so they build beside `uuid.v4`, which holds `random`,
/// in the same module, and print what a native build prints: FIPS 180-4's
/// "abc", the HMAC-SHA-256 of the quick brown fox under "key", and RFC
/// 5869's HKDF case 1.
#[test]
fn uuid_parse_and_the_hashes_build_and_run_freestanding() {
    let source = "pub fn osMain[log](deviceTree: int) -> int:
  read = uuid.parse(\"0190A6F2-3C4D-7E8F-9A0B-1C2D3E4F5A6B\")
  if read is ParseError: return 1
  text = uuid.format(read)
  if text is ParseError: return 2
  print(text)
  print(hash.sha256(\"abc\".bytes()).finish().hex())
  print(hash.sha512(\"abc\".bytes()).finish().hex())
  fox = \"The quick brown fox jumps over the lazy dog\".bytes()
  tag = hmac.sha256(\"key\".bytes(), fox)
  print(tag.hex())
  print(hmac.verify(\"key\".bytes(), fox, tag))
  ikm = Bytes.fromHex(\"0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b\") ?: return 3
  salt = Bytes.fromHex(\"000102030405060708090a0b0c\") ?: return 4
  info = Bytes.fromHex(\"f0f1f2f3f4f5f6f7f8f9\") ?: return 5
  print(hkdf.sha256(ikm, salt, info, 42).hex())
  return 0
";
    let image = build("uuid-and-hashes", source, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    let want = [
        "0190a6f2-3c4d-7e8f-9a0b-1c2d3e4f5a6b",
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
        "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8",
        "true",
        "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865",
        "bare-metal: exit 0",
    ];
    let mut from = 0;
    for line in want {
        let at = output[from..].find(line).unwrap_or_else(|| panic!("`{line}` missing, in order:\n{output}"));
        from += at + line.len();
    }
}

/// `uuid.parse` beside a block call, `.each`, whose region lsc puts in
/// place before it leaves out `uuid.v4` and `uuid.v7`, which hold what
/// bare metal has none of: the two line up, and the image runs.
#[test]
fn uuid_parse_beside_a_block_call_builds_and_runs() {
    let source = "pub fn osMain[log](deviceTree: int) -> int:\n  \
        read = uuid.parse(\"0190A6F2-3C4D-7E8F-9A0B-1C2D3E4F5A6B\")\n  \
        if read is ParseError: return 1\n  \
        let total = 0\n  \
        [1, 2, 3].each(): x =>\n    \
          now total = total.add(x, saturate)\n  \
        print(f'${total} ${read.length()}')\n  \
        return 0\n";
    boots_to("uuid-beside-each", source, DEV, "6 16\nbare-metal: exit 0");
}

/// `Counter` from docs/m7-tasks.md's "Services" section, and
/// tests/programs/services.lsc: a service runs its methods one at a time on
/// its own task, so concurrent calls never race its state.
const COUNTER: &str = "service Counter:\n  let count: int in 0..1_000_000 = 0\n\n  fn add(n: int in 0..10) -> int:\n    k = count\n    if k <= 999_990: now count = k + n\n    count\n\n  fn get() -> int:\n    count\n\n";

/// A service is a task that owns a request queue. `osMain` starts
/// `Counter`, sends it three increments (`await`, dropping each reply),
/// reads the total back with `<=`, and prints it before the image exits.
#[test]
fn a_service_boots_and_counts() {
    let source = format!(
        "{COUNTER}pub fn osMain[log, task](deviceTree: int) -> int:\n  c = Counter()\n  await c.add(1)\n  await c.add(1)\n  await c.add(1)\n  total <= c.get()\n  print(total.text())\n  return 0\n"
    );
    boots_to("a-service-boots", &source, DEV, "3\nbare-metal: exit 0");
}

/// A service's handle is counted on the image too. `osMain` makes
/// 2,000 services with a String field, each called once through a copy of
/// its handle, so each copy's count and release, and the state's
/// `service.drops`, run on the image's own path (lower_services.lsc,
/// `lowerServiceNew`) and every call still finds its state. It checks the
/// answers, not that the memory comes back: tests/compiler_lsc_n9.rs's
/// `lsc_service_instances_are_freed` bounds that on Linux.
#[test]
fn service_handles_are_counted_on_the_image() {
    let source = "service Named:\n  let name: str = \"n\" + \"x\"\n\n  fn size(n: int in 0..10) -> int:\n    name.length() + n\n\npub fn osMain[log](deviceTree: int) -> int:\n  let i = 0\n  let total = 0\n  while i < 2000:\n    c = Named()\n    d = c\n    got <= d.size(1)\n    now total = total.add(got, saturate)\n    now i = i + 1\n  print(total.text())\n  return 0\n";
    boots_to("services-freed", source, DEV, "6000\nbare-metal: exit 0");
}

/// A leaf generator: it yields 0 to `n - 1` and calls nothing.
const UP_TO: &str =
    "fn upTo(n: int) -> Seq<int>:\n  let i = 0\n  while i < n:\n    yield i\n    now i = i + 1\n\n";

/// The lines that start an `osMain` which sets the preempt word, the boot
/// core's block's word 0 ([BOOT_BLOCK]), as a tick would. The Rust lsc's
/// tests built a library-only image whose every 1,000th safe point
/// requested a switch; here the program asks once, at its 1,000th turn,
/// so any `lsc` builds it.
const FIND_THE_BLOCK: &str =
    "  block = bootBlock()\n  if block == 0:\n    print(\"no boot block\")\n    return 1\n";

/// Boots `normal` and `preempted`, each on QEMU `virt`; each console must
/// hold its line.
fn boot_both(name: &str, normal: &str, preempted: &str, normal_want: &str, preempted_want: &str) {
    let normal_image = build(name, normal, DEV);
    let preempted_image = build(&format!("{name}-preempted"), preempted, DEV);
    if !qemu_wanted() {
        return;
    }
    for (image, want) in [(normal_image, normal_want), (preempted_image, preempted_want)] {
        let output = boot_image(&image, "virt");
        assert!(output.contains(want), "unexpected QEMU output from {}:\n{output}", image.display());
    }
}

/// `osMain` starts `ticker`, then sums a leaf generator in a loop whose
/// body calls nothing. Print does not yield and nothing sets the preempt
/// word in the normal program, so the ticker runs only when `osMain` waits
/// for it. Where the loop sets the word, the safe point at the loop's head
/// (or at the `while` head inside the generator) yields to the ticker
/// during the loop.
#[test]
fn a_generator_loop_is_preempted_at_its_safe_point() {
    let normal = format!(
        "{UP_TO}{TICKER}pub fn osMain[log, task](deviceTree: int) -> int:\n  t = task ticker()\n  let sum = 0\n  for x in upTo(100000):\n    now sum = sum.add(x, saturate)\n  print(sum.text())\n  <= t\n  return 0\n"
    );
    let preempted = format!(
        "{UP_TO}{TICKER}{BOOT_BLOCK}pub fn osMain[log, task, arch](deviceTree: int) -> int:\n{FIND_THE_BLOCK}  t = task ticker()\n  let sum = 0\n  for x in upTo(100000):\n    now sum = sum.add(x, saturate)\n    if x == 1000:\n      arch.mmio.write64(block, 1)\n  print(sum.text())\n  <= t\n  return 0\n"
    );
    boot_both(
        "generator-safe-point",
        &normal,
        &preempted,
        "4999950000\ntick\nbare-metal: exit 0",
        "tick\n4999950000\nbare-metal: exit 0",
    );
}

/// `osMain` starts `ticker`, then spins a million times in a `while` loop
/// with no call. Only the safe point at the loop's head can yield there.
#[test]
fn a_spinning_task_is_preempted_at_a_safe_point() {
    let normal = format!(
        "{TICKER}pub fn osMain[log, task](deviceTree: int) -> int:\n  t = task ticker()\n  let i = 0\n  while i < 1000000:\n    now i = i + 1\n  print(\"spun\")\n  <= t\n  return 0\n"
    );
    let preempted = format!(
        "{TICKER}{BOOT_BLOCK}pub fn osMain[log, task, arch](deviceTree: int) -> int:\n{FIND_THE_BLOCK}  t = task ticker()\n  let i = 0\n  while i < 1000000:\n    now i = i + 1\n    if i == 1000:\n      arch.mmio.write64(block, 1)\n  print(\"spun\")\n  <= t\n  return 0\n"
    );
    boot_both(
        "spinning-task",
        &normal,
        &preempted,
        "spun\ntick\nbare-metal: exit 0",
        "tick\nspun\nbare-metal: exit 0",
    );
}

/// The loops inside `cpu.noYield:` have no safe point, while a loop after
/// it keeps one. `osMain` sets the preempt word, then spins inside the
/// block: no safe point takes the word there, so it reads 1 after the
/// block, and the loop after it yields to the ticker, whose dispatch
/// clears it. Without the block, the first loop yields, and the word is 0
/// at once. The Rust lsc's test counted the safe points in its IR.
#[test]
fn loops_inside_cpu_no_yield_have_no_safe_point() {
    let program = |hinted: bool| {
        let (open, pad) = if hinted { ("  cpu.noYield:\n", "  ") } else { ("", "") };
        format!(
            "{TICKER}{BOOT_BLOCK}pub fn osMain[log, task, arch, cpu](deviceTree: int) -> int:\n{FIND_THE_BLOCK}  \
             t = task ticker()\n  let i = 0\n\
             {open}{pad}  arch.mmio.write64(block, 1)\n{pad}  while i < 1000:\n{pad}    now i = i + 1\n  \
             held = arch.mmio.read64(block)\n  let k = 0\n  while k < 1000:\n    now k = k + 1\n  \
             after = arch.mmio.read64(block)\n  print(f'held ${{held}} after ${{after}}')\n  <= t\n  return 0\n"
        )
    };
    boot_both(
        "no-yield",
        &program(false),
        &program(true),
        "tick\nheld 0 after 0\nbare-metal: exit 0",
        "tick\nheld 1 after 0\nbare-metal: exit 0",
    );
}

/// `print` at every level of a recursion 2,000 calls deep. Its frames cross
/// several segments, so some prints start near the end of a segment.
const PRINT_AT_EVERY_LEVEL: &str = "fn down[log](n: int):\n  print(n)\n  if n > 0:\n    down(n.sub(1, saturate))\n\npub fn osMain[log](deviceTree: int) -> int:\n  down(1999)\n  return 0\n";

/// `print` runs on the printing task's own segment, and its checked
/// entries move it to a new segment when the current one has too little
/// left, so the output is exact at every depth. The Rust lsc's test also
/// measured the reserve left at print's deepest call, through an LLVM hook.
#[test]
fn print_near_the_end_of_a_segment_keeps_the_helper_reserve() {
    let expected = (0..2000).rev().map(|n| format!("{n}\n")).collect::<String>() + "bare-metal: exit 0\n";
    boots_to("print-at-every-level", PRINT_AT_EVERY_LEVEL, DEV, &expected);
}

/// The stub moves the device tree to the first page past the image, so
/// `osMain`'s argument is `round_up(arch.image.end(), 4096)`, and the copy
/// starts with the FDT magic 0xd00dfeed, big-endian; at EL1 and at EL2.
#[test]
fn the_device_tree_moves_to_the_first_page_past_the_image_under_qemu() {
    let source = "pub fn osMain[log, arch](deviceTree: int) -> int:\n  \
        t = deviceTree.to(uint64, wrap)\n  \
        target = arch.image.end().add(4095, saturate).bitAnd(0xffff_ffff_ffff_f000)\n  \
        let magic: uint64 = 0\n  \
        let i: uint64 = 0\n  \
        while i < 4:\n    \
          now magic = magic.shiftLeft(8, wrap).bitOr(uint64(arch.mmio.read8(t.add(i, saturate))))\n    \
          now i = i + 1\n  \
        print(\"tree \" + t.text() + \" \" + target.text() + \" \" + magic.text())\n  \
        if t == target and magic == 0xd00d_feed:\n    \
          print(\"tree ok\")\n  \
        return 0\n";
    let image = build("tree-move", source, DEV);
    if !qemu_wanted() {
        return;
    }
    for machine in ["virt", "virt,virtualization=on"] {
        let output = boot_image(&image, machine);
        assert!(
            output.contains("tree ok\nbare-metal: exit 0"),
            "{machine}: unexpected QEMU output:\n{output}"
        );
    }
}

/// The RFC 1071 sum over 1,460 bytes, one `u16Be` per word against two
/// `get` calls per word, five rounds of ten sums each.
const SUM16_BENCH: &str = r#"fn sumWords(b: Bytes) -> uint32:
  let sum = uint32(0)
  let i = 0
  while i < 1459:
    now sum = sum.add(uint32(b.u16Be(i) ?: 0), wrap)
    now i = i + 2
  sum

fn sumGets(b: Bytes) -> uint32:
  let sum = uint32(0)
  let i = 0
  while i < 1459:
    high = uint32(b.get(i) ?: 0)
    low = uint32(b.get(i + 1) ?: 0)
    now sum = sum.add(high.shiftLeft(8, wrap).bitOr(low), wrap)
    now i = i + 2
  sum

pub fn osMain[log, arch](deviceTree: int) -> int:
  mut b = Bytes.withCapacity(1460)
  let k = 0
  while k < 1460:
    now b.push(uint8(k % 251))
    now k = k + 1
  let round = 0
  while round < 5:
    let words = uint32(0)
    let gets = uint32(0)
    t0 = arch.sysreg.readCntvctEl0()
    let n = 0
    while n < 10:
      now words = words.add(sumWords(b), wrap)
      now n = n + 1
    t1 = arch.sysreg.readCntvctEl0()
    now n = 0
    while n < 10:
      now gets = gets.add(sumGets(b), wrap)
      now n = n + 1
    t2 = arch.sysreg.readCntvctEl0()
    print(f'bench ${t1.sub(t0, wrap)} ${t2.sub(t1, wrap)} ${words} ${gets}')
    now round = round + 1
  0
"#;

/// A fixed-width read is inline, so under QEMU (TCG) the `u16Be` loop's
/// best round takes at most 4 times the two-`get` loop's. The best of five
/// rounds drops a round that the host's load slowed.
#[test]
fn u16_be_reads_cost_about_two_gets_under_qemu() {
    let image = build("sum16-bench", SUM16_BENCH, DEV);
    if !qemu_wanted() {
        return;
    }
    let output = boot_image(&image, "virt");
    assert!(output.contains("bare-metal: exit 0"), "unexpected QEMU output:\n{output}");
    let rounds: Vec<Vec<u64>> = output
        .lines()
        .filter_map(|line| line.strip_prefix("bench "))
        .map(|rest| rest.split(' ').map(|field| field.parse().unwrap()).collect())
        .collect();
    assert_eq!(rounds.len(), 5, "unexpected QEMU output:\n{output}");
    for round in &rounds {
        assert_eq!(round[2], round[3], "the two sums differ:\n{output}");
    }
    let words = rounds.iter().map(|round| round[0]).min().unwrap();
    let gets = rounds.iter().map(|round| round[1]).min().unwrap();
    println!("best of five rounds, in counter ticks: u16Be {words}, two get {gets}");
    assert!(words <= 4 * gets, "u16Be took {words} ticks against {gets} for two get:\n{output}");
}

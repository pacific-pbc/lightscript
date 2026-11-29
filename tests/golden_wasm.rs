//! Golden tests for `--target wasm32`: each
//! program tests/wasm/programs.txt names, from tests/programs/, builds as
//! one WebAssembly module, runs under node through tests/wasm/host.mjs, and
//! prints the lines of its `// expect:` comments with the exit status of
//! its `// exit:` comment or 0, as tests/golden.rs holds the native build
//! to. The list only grows: a program joins it once the wasm32 target runs
//! it, and a listed program that stops building or matching fails here.
//!
//! The third column is our own WebAssembly VM, lsc/wasm (docs/wasm-vm.md):
//! each module also runs under lib/wasm/harness/run, built once per test
//! run (tests/support/shared_build.rs), which gives the module the same
//! imports as host.mjs. It must print what the `// expect:` lines say, and
//! the same standard output, standard error and status as node, byte for
//! byte. Its own lines on standard error start `wasm run: ` where host.mjs's
//! start `host.mjs: `, with the same words after: a module that did not
//! load gives 125, a trap 134. The VM runs on a bounded budget of fuel
//! (`VM_FUEL`), so a runaway program fails, with status 124, rather than
//! hangs. The programs tests/wasm/vm_slow.txt lists, which the VM takes
//! over 10 s to run in full today, run there only to `VM_SLOW_FUEL`
//! fuel (instructions, and a host call's bytes), and must print the start of node's output by then.
//!
//! The node column skips cleanly, printing a message, when `node` is not on
//! PATH, except on CI: with `CI` set, a missing `node` fails, as in
//! tests/golden_node.rs. The VM column needs nothing from the host.

#[path = "support/shared_build.rs"]
mod shared_build;

use shared_build::cpu_limit;

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/pick_jobs.rs"]
mod pick_jobs;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// How much CPU time one child may take.
const LIMIT: Duration = Duration::from_secs(20);

fn within_limit(cmd: &mut Command, path: &Path) -> std::process::Output {
    cpu_limit::run(cmd, LIMIT).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// How much CPU time one run of a module under the VM may take: a
/// backstop, as `VM_FUEL` ends a runaway run well within it.
const VM_LIMIT: Duration = Duration::from_secs(120);

/// The fuel one module may spend under the VM, its instructions and each
/// byte a host call prints or fills (docs/wasm-vm.md,
/// "fuel"): about a minute of the VM's time on main on Nov 15 (some 30
/// million a second on a CI host), where the slowest program the VM runs in
/// full took about 6 s. Fuel counts the same on every box, so a loaded one
/// doesn't fail a program that a quiet one passes.
const VM_FUEL: &str = "2000000000";

/// The fuel a program of tests/wasm/vm_slow.txt may spend under the VM:
/// what it prints by then must start node's output.
const VM_SLOW_FUEL: &str = "100000000";

/// How much CPU time building the VM's runner may take.
const VM_BUILD_LIMIT: Duration = Duration::from_secs(600);

/// The marker of the VM runner's own lines on standard error, as
/// `host.mjs: ` marks host.mjs's.
const VM_MARKER: &str = "wasm run: ";

/// lib/wasm/harness/run, the VM's runner for these modules, built once per
/// test run and shared by each test process (tests/support/shared_build.rs).
fn vm() -> &'static Path {
    static BUILT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BUILT.get_or_init(|| {
        let command = |building: &Path| {
            let mut command = Command::new(lsc_test_compiler::path());
            command
                .arg("build")
                .arg(root().join("lib/wasm/harness/run"))
                .arg("-o")
                .arg(building.join("wasm-run"));
            command
        };
        let program = shared_build::Program {
            name: "wasm-run",
            compiler: lsc_test_compiler::path(),
            sources: &["lib/wasm"],
            inputs: &["build", "lib/wasm/harness/run"],
            limit: VM_BUILD_LIMIT,
            command: &command,
        };
        shared_build::build(&program).0
    })
}

/// Runs `module` under the VM with `fuel`, or says why the run didn't end,
/// such as the CPU limit.
fn run_vm(module: &Path, fuel: &str) -> Result<std::process::Output, String> {
    let mut command = Command::new(vm());
    command.arg("--fuel").arg(fuel).arg(module).stdin(Stdio::null());
    cpu_limit::run(&mut command, VM_LIMIT)
}

/// The names tests/wasm/vm_slow.txt lists: programs the VM runs only to
/// `VM_SLOW_FUEL`, as the file says why.
fn vm_slow() -> Vec<String> {
    let text = std::fs::read_to_string(root().join("tests/wasm/vm_slow.txt")).unwrap();
    text.lines()
        .map(|l| l.split('#').next().unwrap().trim())
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn directive(source: &str, key: &str) -> Vec<String> {
    let key = format!(" {key}:");
    source
        .lines()
        .filter_map(|l| comments::directive(l, &key))
        .map(|rest| rest.strip_prefix(' ').unwrap_or(rest).to_string())
        .collect()
}

/// The names tests/wasm/programs.txt lists, in its order: each line that is
/// not empty and not a `#` comment.
fn listed() -> Vec<String> {
    let text = std::fs::read_to_string(root().join("tests/wasm/programs.txt")).unwrap();
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect()
}

/// `true` when `node` answers on PATH. Off CI its absence skips these tests
/// cleanly; with `CI` set it fails.
fn node_available() -> bool {
    match Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status() {
        Ok(_) => true,
        // Only a `node` that isn't there skips; any other failure to start
        // it, such as a permission error, fails the test.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            assert!(std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
            false
        }
        Err(error) => panic!("`node --version` did not start: {error}"),
    }
}

/// A module that doesn't load is the host's failure, marked on standard
/// error, never a program's status: a file that only starts like a module
/// gives 125 and the `host.mjs: ` line that `check_one` fails on.
#[test]
fn the_host_marks_a_module_that_does_not_load() {
    if !node_available() {
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden_wasm");
    std::fs::create_dir_all(&dir).unwrap();
    let module = dir.join("broken.wasm");
    std::fs::write(&module, b"\0asm\x01\0\0\0\x01\xff").unwrap();
    let run =
        within_limit(Command::new("node").arg(root().join("tests/wasm/host.mjs")).arg(&module), &module);
    assert_eq!(run.status.code(), Some(125), "{}", String::from_utf8_lossy(&run.stderr));
    assert!(String::from_utf8_lossy(&run.stderr).starts_with("host.mjs: the module did not load: "));
}

/// A module with only `memory` and `main`, whose body is `body` with no
/// locals: hand-encoded, so the host's own handling is tested apart from
/// lsc2.
fn tiny_module(body: &[u8]) -> Vec<u8> {
    let mut out = b"\0asm\x01\0\0\0".to_vec();
    // One type, () -> i32; one function of it; one memory of one page.
    out.extend_from_slice(&[0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7f]);
    out.extend_from_slice(&[0x03, 0x02, 0x01, 0x00]);
    out.extend_from_slice(&[0x05, 0x03, 0x01, 0x00, 0x01]);
    out.extend_from_slice(&[0x07, 0x11, 0x02, 0x06]);
    out.extend_from_slice(b"memory");
    out.extend_from_slice(&[0x02, 0x00, 0x04]);
    out.extend_from_slice(b"main");
    out.extend_from_slice(&[0x00, 0x00]);
    // The code: one body of no locals, then `body` and `end`.
    let size = u8::try_from(body.len() + 2).unwrap();
    out.extend_from_slice(&[0x0a, size + 2, 0x01, size, 0x00]);
    out.extend_from_slice(body);
    out.push(0x0b);
    out
}

/// A trap and a program's own status 134 give the same status, and only
/// the trap gives the `host.mjs: ` line that `check_one` fails on.
#[test]
fn the_host_marks_a_trap_and_not_a_status() {
    if !node_available() {
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden_wasm");
    std::fs::create_dir_all(&dir).unwrap();
    let host = root().join("tests/wasm/host.mjs");
    // `unreachable`
    let trapping = dir.join("trapping.wasm");
    std::fs::write(&trapping, tiny_module(&[0x00])).unwrap();
    let run = within_limit(Command::new("node").arg(&host).arg(&trapping), &trapping);
    assert_eq!(run.status.code(), Some(134), "{}", String::from_utf8_lossy(&run.stderr));
    assert!(String::from_utf8_lossy(&run.stderr).starts_with("host.mjs: the module trapped: "));
    // `i32.const 134`
    let status = dir.join("status-134.wasm");
    std::fs::write(&status, tiny_module(&[0x41, 0x86, 0x01])).unwrap();
    let run = within_limit(Command::new("node").arg(&host).arg(&status), &status);
    assert_eq!(run.status.code(), Some(134));
    assert_eq!(String::from_utf8_lossy(&run.stderr), "");
}

/// The VM gives a module that does not load, a trap and a program's own
/// status 134 as host.mjs does, with its own marker in place of
/// `host.mjs: `, and ends a fuel-limited infinite loop with 124.
#[test]
fn the_vm_marks_what_the_host_marks() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden_wasm");
    std::fs::create_dir_all(&dir).unwrap();
    let broken = dir.join("vm-broken.wasm");
    std::fs::write(&broken, b"\0asm\x01\0\0\0\x01\xff").unwrap();
    let run = run_vm(&broken, VM_FUEL).unwrap();
    assert_eq!(run.status.code(), Some(125), "{}", String::from_utf8_lossy(&run.stderr));
    assert!(String::from_utf8_lossy(&run.stderr).starts_with("wasm run: the module did not load: "));
    // `unreachable`
    let trapping = dir.join("vm-trapping.wasm");
    std::fs::write(&trapping, tiny_module(&[0x00])).unwrap();
    let run = run_vm(&trapping, VM_FUEL).unwrap();
    assert_eq!(run.status.code(), Some(134), "{}", String::from_utf8_lossy(&run.stderr));
    assert!(String::from_utf8_lossy(&run.stderr).starts_with("wasm run: the module trapped: "));
    // `i32.const 134`
    let status = dir.join("vm-status-134.wasm");
    std::fs::write(&status, tiny_module(&[0x41, 0x86, 0x01])).unwrap();
    let run = run_vm(&status, VM_FUEL).unwrap();
    assert_eq!(run.status.code(), Some(134));
    assert_eq!(String::from_utf8_lossy(&run.stderr), "");
    // `loop (br 0) end; i32.const 0`: runs until the fuel is spent.
    let forever = dir.join("vm-forever.wasm");
    std::fs::write(&forever, tiny_module(&[0x03, 0x40, 0x0c, 0x00, 0x0b, 0x41, 0x00])).unwrap();
    let run = run_vm(&forever, "1000000").unwrap();
    assert_eq!(run.status.code(), Some(124), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stderr), "wasm run: the module ran out of fuel: 1000000\n");
}

/// `bytes` as one section of id `id`, with its size. Every section and
/// body here is under 128 bytes, so each size is one LEB128 byte.
fn section(id: u8, bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![id, u8::try_from(bytes.len()).unwrap()];
    assert!(bytes.len() < 128);
    out.extend_from_slice(bytes);
    out
}

/// `text` as a WebAssembly name: its length, then its bytes.
fn name(text: &str) -> Vec<u8> {
    let mut out = vec![u8::try_from(text.len()).unwrap()];
    out.extend_from_slice(text.as_bytes());
    out
}

/// The import of host.mjs's function `index` (0 `write`, 1 `error`, 2
/// `fill`) in a module of `host_module`.
const WRITE: u8 = 0;
const ERROR: u8 = 1;
const FILL: u8 = 2;

/// `i32.const pointer`, `i32.const length`, then a call of import `import`:
/// one host call, three instructions. Both under 64, one LEB128 byte each.
fn host_call(import: u8, pointer: u8, length: u8) -> Vec<u8> {
    assert!(pointer < 64 && length < 64);
    vec![0x41, pointer, 0x41, length, 0x10, import]
}

/// A module that imports host.mjs's three functions (functions 0 to 2),
/// exports one page of `memory` and `main` (function 3), whose body is
/// `main`, and, given `start`, a start function (function 4) of that body:
/// hand-encoded, as `tiny_module`.
fn host_module(start: Option<&[u8]>, main: &[u8]) -> Vec<u8> {
    host_module_with(start, main, Extra::default())
}

/// What `host_module_with` adds to `host_module`'s module.
#[derive(Default)]
struct Extra {
    /// The memory's pages beyond the first.
    more_pages: u8,
    /// An empty table and an active elem segment of one function at 0,
    /// past its end, so instantiation traps.
    elem_past_the_end: bool,
    /// An active data segment of one byte at 65,536, past the end of a
    /// one-page memory, so instantiation traps.
    data_past_the_end: bool,
}

/// `host_module`'s module with `extra`'s sections.
fn host_module_with(start: Option<&[u8]>, main: &[u8], extra: Extra) -> Vec<u8> {
    let mut out = b"\0asm\x01\0\0\0".to_vec();
    // Types: 0 () -> i32, 1 (i32, i32) -> (), 2 () -> ().
    out.extend(section(1, &[0x03, 0x60, 0x00, 0x01, 0x7f, 0x60, 0x02, 0x7f, 0x7f, 0x00, 0x60, 0x00, 0x00]));
    let mut imports = vec![0x03];
    for (module, field) in [("lsc:print", "write"), ("lsc:print", "error"), ("lsc:random", "fill")] {
        imports.extend(name(module));
        imports.extend(name(field));
        imports.extend_from_slice(&[0x00, 0x01]);
    }
    out.extend(section(2, &imports));
    out.extend(section(3, if start.is_some() { &[0x02, 0x00, 0x02][..] } else { &[0x01, 0x00][..] }));
    if extra.elem_past_the_end {
        // One funcref table of no elements.
        out.extend(section(4, &[0x01, 0x70, 0x00, 0x00]));
    }
    out.extend(section(5, &[0x01, 0x00, 1 + extra.more_pages]));
    let mut exports = vec![0x02];
    exports.extend(name("memory"));
    exports.extend_from_slice(&[0x02, 0x00]);
    exports.extend(name("main"));
    exports.extend_from_slice(&[0x00, 0x03]);
    out.extend(section(7, &exports));
    if start.is_some() {
        out.extend(section(8, &[0x04]));
    }
    if extra.elem_past_the_end {
        // Active, table 0, at `i32.const 0`, function 3 (`main`).
        out.extend(section(9, &[0x01, 0x00, 0x41, 0x00, 0x0b, 0x01, 0x03]));
    }
    let mut code = vec![if start.is_some() { 0x02 } else { 0x01 }];
    for body in std::iter::once(main).chain(start) {
        // No locals, the body, `end`.
        let mut function = vec![0x00];
        function.extend_from_slice(body);
        function.push(0x0b);
        code.push(u8::try_from(function.len()).unwrap());
        code.extend(function);
    }
    out.extend(section(10, &code));
    if extra.data_past_the_end {
        // Active, memory 0, at `i32.const 65536`, one byte.
        out.extend(section(11, &[0x01, 0x00, 0x41, 0x80, 0x80, 0x04, 0x0b, 0x01, 0x2a]));
    }
    out
}

/// Runs `module` under the VM, and under host.mjs where node is on PATH.
fn under_both(module: &Path, node: bool) -> (std::process::Output, Option<std::process::Output>) {
    let vm_run = run_vm(module, VM_FUEL).unwrap();
    let node_run = node.then(|| {
        within_limit(Command::new("node").arg(root().join("tests/wasm/host.mjs")).arg(module), module)
    });
    (vm_run, node_run)
}

/// `run`'s status, stdout and stderr, with host.mjs's marker read as the
/// VM's.
fn seen(run: &std::process::Output) -> (Option<i32>, Vec<u8>, String) {
    let stderr = String::from_utf8_lossy(&run.stderr).replacen("host.mjs: ", VM_MARKER, 1);
    (run.status.code(), run.stdout.clone(), stderr)
}

/// A module whose `main` is its import of `write`, as `() -> i32`: a JS
/// function takes any type, so host.mjs's `write` runs with no arguments,
/// writes nothing, and `main` gives 0.
fn import_main_module() -> Vec<u8> {
    let mut out = b"\0asm\x01\0\0\0".to_vec();
    out.extend(section(1, &[0x01, 0x60, 0x00, 0x01, 0x7f]));
    let mut imports = vec![0x01];
    imports.extend(name("lsc:print"));
    imports.extend(name("write"));
    imports.extend_from_slice(&[0x00, 0x00]);
    out.extend(section(2, &imports));
    out.extend(section(5, &[0x01, 0x00, 0x01]));
    let mut exports = vec![0x02];
    exports.extend(name("memory"));
    exports.extend_from_slice(&[0x02, 0x00]);
    exports.extend(name("main"));
    exports.extend_from_slice(&[0x00, 0x00]);
    out.extend(section(7, &exports));
    out
}

/// The runner's edges against host.mjs, on hand-built modules: a `main`
/// that is an import, a file that can't be read, a fill over 64 KiB, prints
/// and fills of no bytes at a pointer past memory's end, and a trap in a
/// start function or an active segment. The VM must give what the comment
/// on each says; where node is on PATH, host.mjs must agree.
#[test]
fn the_vm_agrees_with_host_mjs_at_the_edges() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden_wasm");
    std::fs::create_dir_all(&dir).unwrap();
    let node = node_available();
    let ok = (Some(0), Vec::new(), String::new());

    // A `main` that is an import runs no instruction: no fuel at all is
    // enough, and it gives 0.
    let import_main = dir.join("vm-import-main.wasm");
    std::fs::write(&import_main, import_main_module()).unwrap();
    for fuel in ["0", "1"] {
        assert_eq!(seen(&run_vm(&import_main, fuel).unwrap()), ok, "--fuel {fuel}");
    }
    let (vm_run, node_run) = under_both(&import_main, node);
    assert_eq!(seen(&vm_run), ok);
    if let Some(node_run) = node_run {
        assert_eq!(seen(&node_run), ok, "host.mjs");
    }

    // A file that isn't there, and a folder: node's words for each.
    let missing = dir.join("vm-no-such-module.wasm");
    let _ = std::fs::remove_file(&missing);
    let folder = dir.join("vm-a-folder.wasm");
    std::fs::create_dir_all(&folder).unwrap();
    for (path, why) in [
        (&missing, format!("ENOENT: no such file or directory, open '{}'", missing.display())),
        (&folder, "EISDIR: illegal operation on a directory, read".to_string()),
    ] {
        let want = (Some(125), Vec::new(), format!("{VM_MARKER}the module did not load: {why}\n"));
        let (vm_run, node_run) = under_both(path, node);
        assert_eq!(seen(&vm_run), want, "{}", path.display());
        if let Some(node_run) = node_run {
            assert_eq!(seen(&node_run), want, "host.mjs, {}", path.display());
        }
    }

    // `fill` of 100,000 bytes, two chunks of host.mjs's 65,536, into two
    // pages, then `write` of its last 64 bytes, then `i32.const 0`.
    let mut body = vec![0x41, 0x00, 0x41, 0xa0, 0x8d, 0x06, 0x10, FILL];
    body.extend_from_slice(&[0x41, 0xe0, 0x8c, 0x06, 0x41, 0xc0, 0x00, 0x10, WRITE]);
    body.extend_from_slice(&[0x41, 0x00]);
    let big_fill = dir.join("vm-big-fill.wasm");
    std::fs::write(&big_fill, host_module_with(None, &body, Extra { more_pages: 1, ..Extra::default() }))
        .unwrap();
    let (vm_run, node_run) = under_both(&big_fill, node);
    for (run, who) in
        std::iter::once((&vm_run, "the VM")).chain(node_run.as_ref().map(|run| (run, "host.mjs")))
    {
        let (status, stdout, stderr) = seen(run);
        assert_eq!((status, stdout.len(), stderr.as_str()), (Some(0), 64, ""), "{who}");
        // 64 random bytes are all 0 once in 2^512 runs.
        assert!(stdout.iter().any(|&byte| byte != 0), "{who}: the fill's end is still 0");
    }

    // `write`, `error` and `fill` of no bytes at 4,294,967,295 (`i32.const
    // -1`), far past memory's end, do nothing.
    let mut body = Vec::new();
    for import in [WRITE, ERROR, FILL] {
        body.extend_from_slice(&[0x41, 0x7f, 0x41, 0x00, 0x10, import]);
    }
    body.extend_from_slice(&[0x41, 0x00]);
    let nothing = dir.join("vm-nothing-past-the-end.wasm");
    std::fs::write(&nothing, host_module(None, &body)).unwrap();
    let (vm_run, node_run) = under_both(&nothing, node);
    assert_eq!(seen(&vm_run), ok);
    if let Some(node_run) = node_run {
        assert_eq!(seen(&node_run), ok, "host.mjs");
    }

    // A trap in the start function (`unreachable`), in an active elem
    // segment and in an active data segment: the module did not load. The
    // trap's message is the engine's own, so only the marker is compared.
    let main = [0x41, 0x00];
    for (label, module) in [
        ("start", host_module(Some(&[0x00][..]), &main)),
        ("elem", host_module_with(None, &main, Extra { elem_past_the_end: true, ..Extra::default() })),
        ("data", host_module_with(None, &main, Extra { data_past_the_end: true, ..Extra::default() })),
    ] {
        let path = dir.join(format!("vm-trap-in-{label}.wasm"));
        std::fs::write(&path, module).unwrap();
        let (vm_run, node_run) = under_both(&path, node);
        for (run, who) in
            std::iter::once((&vm_run, "the VM")).chain(node_run.as_ref().map(|run| (run, "host.mjs")))
        {
            let (status, stdout, stderr) = seen(run);
            assert_eq!((status, stdout.len()), (Some(125), 0), "{label}, {who}: {stderr}");
            assert!(
                stderr.starts_with(&format!("{VM_MARKER}the module did not load: "))
                    && stderr.lines().count() == 1,
                "{label}, {who}: {stderr}"
            );
        }
    }
}

/// A start function's print or fill of any bytes fails to load the module,
/// under the VM as under host.mjs, which has no memory until instantiate
/// returns; one of no bytes does nothing. Where node is on PATH, host.mjs
/// runs the same modules and the two must agree.
#[test]
fn the_vm_refuses_a_start_function_that_prints_or_fills() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden_wasm");
    std::fs::create_dir_all(&dir).unwrap();
    let node = node_available();
    let host = root().join("tests/wasm/host.mjs");
    let refused = "the module did not load: Cannot read properties of null (reading 'buffer')\n";
    for (import, label) in [(WRITE, "write"), (ERROR, "error"), (FILL, "fill")] {
        for length in [0, 1] {
            let module = dir.join(format!("vm-start-{label}-{length}.wasm"));
            // main: `i32.const 7`.
            std::fs::write(
                &module,
                host_module(Some(host_call(import, 0, length).as_slice()), &[0x41, 0x07]),
            )
            .unwrap();
            let vm_run = run_vm(&module, VM_FUEL).unwrap();
            let what = format!("{label} of {length} from the start function");
            let vm_stderr = String::from_utf8_lossy(&vm_run.stderr).into_owned();
            if length == 0 {
                assert_eq!((vm_run.status.code(), vm_stderr.as_str()), (Some(7), ""), "{what}");
            } else {
                assert_eq!(
                    (vm_run.status.code(), vm_stderr),
                    (Some(125), format!("{VM_MARKER}{refused}")),
                    "{what}"
                );
            }
            assert_eq!(vm_run.stdout, b"", "{what}");
            if length == 1 {
                // At fuel 3, the start function's four-unit run leaves
                // debt 1; its nonempty host call still produces the load
                // error.
                let run = run_vm(&module, "3").unwrap();
                assert_eq!(
                    (
                        run.status.code(),
                        run.stdout.as_slice(),
                        String::from_utf8_lossy(&run.stderr).into_owned()
                    ),
                    (Some(125), &b""[..], format!("{VM_MARKER}{refused}")),
                    "{what}, --fuel 3"
                );
            }
            if node {
                let node_run = within_limit(Command::new("node").arg(&host).arg(&module), &module);
                let node_stderr = String::from_utf8_lossy(&node_run.stderr).into_owned();
                assert_eq!(
                    (
                        node_run.status.code(),
                        node_stderr.replacen("host.mjs: ", VM_MARKER, 1),
                        node_run.stdout
                    ),
                    (
                        vm_run.status.code(),
                        String::from_utf8_lossy(&vm_run.stderr).into_owned(),
                        vm_run.stdout
                    ),
                    "{what}: node and the VM differ"
                );
            }
        }
    }
}

/// `--fuel` charges every round the VM runs, each once: the start
/// function's, each host call's and the last, which returns.
#[test]
fn the_vm_charges_every_round_of_fuel() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden_wasm");
    std::fs::create_dir_all(&dir).unwrap();
    let ran = |module: &Path, fuel: &str| {
        let run = run_vm(module, fuel).unwrap();
        (run.status.code(), String::from_utf8_lossy(&run.stderr).into_owned())
    };
    let out_of = |fuel: &str| (Some(124), format!("{VM_MARKER}the module ran out of fuel: {fuel}\n"));
    // An empty start function (its `end`: 1) and a main of `i32.const 0`
    // and `end` (2): 3 in all.
    let started = dir.join("vm-fuel-start.wasm");
    std::fs::write(&started, host_module(Some(&[][..]), &[0x41, 0x00])).unwrap();
    assert_eq!(ran(&started, "2"), out_of("2"));
    assert_eq!(ran(&started, "3"), (Some(0), String::new()));
    // Three host calls of no bytes (3 each), `i32.const 0` and `end`: 11, in
    // four rounds.
    let mut body = Vec::new();
    for import in [WRITE, ERROR, FILL] {
        body.extend(host_call(import, 0, 0));
    }
    body.extend_from_slice(&[0x41, 0x00]);
    let calls = dir.join("vm-fuel-calls.wasm");
    std::fs::write(&calls, host_module(None, &body)).unwrap();
    for fuel in ["1", "3", "4", "9", "10"] {
        assert_eq!(ran(&calls, fuel), out_of(fuel), "--fuel {fuel}");
    }
    assert_eq!(ran(&calls, "11"), (Some(0), String::new()));
    // A start function of one such call (4 with its `end`) before the same
    // main: 15, in six rounds.
    let both = dir.join("vm-fuel-start-and-calls.wasm");
    std::fs::write(&both, host_module(Some(host_call(WRITE, 0, 0).as_slice()), &body)).unwrap();
    for fuel in ["3", "4", "14"] {
        assert_eq!(ran(&both, fuel), out_of(fuel), "start and calls, --fuel {fuel}");
    }
    assert_eq!(ran(&both, "15"), (Some(0), String::new()));
}

/// `--fuel` charges each byte a host call prints or fills, one fuel each,
/// before any goes out and before the host touches memory: a write, error
/// or fill of 3 bytes (3 instructions and 3 bytes) then `i32.const 0` and
/// `end`, 8 in all; the same calls past memory's end, which trap with ample
/// fuel and stop on fuel when their host bytes are unaffordable; and a fill
/// of 32 bytes then a write of them, which shows the fill is paid.
#[test]
fn the_vm_charges_the_bytes_a_host_call_prints_or_fills() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden_wasm");
    std::fs::create_dir_all(&dir).unwrap();
    let out_of = |fuel: &str| format!("{VM_MARKER}the module ran out of fuel: {fuel}\n");
    let streams = |run: &std::process::Output| (run.status.code(), run.stdout.clone(), run.stderr.clone());
    for (import, name) in [(WRITE, "write"), (ERROR, "error"), (FILL, "fill")] {
        let mut body = host_call(import, 0, 3);
        body.extend_from_slice(&[0x41, 0x00]);
        let module = dir.join(format!("vm-fuel-bytes-{name}.wasm"));
        std::fs::write(&module, host_module(None, &body)).unwrap();
        // What the call's three bytes put on standard output and standard
        // error: memory at 0 is zeros, and a fill shows on neither.
        let bytes_out = if import == WRITE { vec![0u8; 3] } else { Vec::new() };
        let bytes_err = if import == ERROR { vec![0u8; 3] } else { Vec::new() };
        // The body is one straight-line run of 5, paid whole before it
        // starts: at 3 the run itself is more than the total; at
        // 5, 6 and 7 the run is paid but the call's three host bytes are
        // not. Only the runner's fuel diagnostic is emitted.
        for fuel in ["3", "5", "6", "7"] {
            let run = run_vm(&module, fuel).unwrap();
            assert_eq!(
                streams(&run),
                (Some(124), Vec::new(), out_of(fuel).into_bytes()),
                "{name}, --fuel {fuel}"
            );
        }
        // At 8 the run and the bytes are paid, with none left: the rest of
        // the paid run finishes.
        let run = run_vm(&module, "8").unwrap();
        assert_eq!(streams(&run), (Some(0), bytes_out, bytes_err), "{name}, --fuel 8");

        // The same call of 3 bytes at 4,294,967,295 (`i32.const -1`), far
        // past memory's end: with ample fuel it traps, but with too little
        // for its bytes the run ends on fuel before the host touches
        // memory.
        let mut body = vec![0x41, 0x7f, 0x41, 0x03, 0x10, import];
        body.extend_from_slice(&[0x41, 0x00]);
        let past = dir.join(format!("vm-fuel-bytes-{name}-past-the-end.wasm"));
        std::fs::write(&past, host_module(None, &body)).unwrap();
        let run = run_vm(&past, VM_FUEL).unwrap();
        assert_eq!(
            (run.status.code(), run.stdout.is_empty()),
            (Some(134), true),
            "{name} past the end, --fuel {VM_FUEL}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert!(
            String::from_utf8_lossy(&run.stderr).starts_with(&format!("{VM_MARKER}the module trapped: ")),
            "{name} past the end: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        for fuel in ["3", "5"] {
            let run = run_vm(&past, fuel).unwrap();
            assert_eq!(
                streams(&run),
                (Some(124), Vec::new(), out_of(fuel).into_bytes()),
                "{name} past the end, --fuel {fuel}"
            );
        }
    }

    // A fill of 32 bytes at 0, then a write of them: 3 + 32 + 3 + 32 + 2
    // = 72. The written bytes show the fill ran once paid for (32 random
    // bytes are all 0 once in 2^256 runs).
    let mut body = host_call(FILL, 0, 32);
    body.extend(host_call(WRITE, 0, 32));
    body.extend_from_slice(&[0x41, 0x00]);
    let fill_then_write = dir.join("vm-fuel-bytes-fill-then-write.wasm");
    std::fs::write(&fill_then_write, host_module(None, &body)).unwrap();
    let run = run_vm(&fill_then_write, "72").unwrap();
    assert_eq!(
        (run.status.code(), run.stdout.len(), run.stderr.as_slice()),
        (Some(0), 32, &b""[..]),
        "fill then write, --fuel 72"
    );
    assert!(run.stdout.iter().any(|&byte| byte != 0), "fill then write, --fuel 72: the fill is still 0");
    // The fill is paid, but the write's 32 bytes are not: 69 leaves 29
    // after the run's 8 and the fill's 32.
    let run = run_vm(&fill_then_write, "69").unwrap();
    assert_eq!(
        streams(&run),
        (Some(124), Vec::new(), out_of("69").into_bytes()),
        "fill then write, --fuel 69"
    );
}

/// The fuel lib/wasm/harness/run hands out per round (`round_fuel`).
const VM_ROUND: u64 = 100_000_000;

/// What `boundary_module`'s callee does after its frame is set up.
#[derive(Clone, Copy)]
enum Tail {
    /// A host call that prints no bytes, as the callee's only run.
    HostCall,
    /// A `memory.fill` of 4,096 bytes (256 fuel) at the end of the
    /// callee's run.
    Fill,
}

/// A module whose `main` (function 3) fills `pad` bytes, then fills a
/// whole 64 KiB page `loops` times (4,096 fuel each), then calls function
/// 4, a callee of 48,000 i64 locals (the validator takes at most
/// 50,000), whose frame costs 3,000 at once after its setup, and whose
/// body is `tail`; `main` then returns 0.
/// Imports and exports are `host_module`'s; the memory has two pages.
fn boundary_module(pad: u32, loops: u32, tail: Tail) -> Vec<u8> {
    let mut out = b"\0asm\x01\0\0\0".to_vec();
    // Types: 0 () -> i32, 1 (i32, i32) -> (), 2 () -> ().
    out.extend(section(1, &[0x03, 0x60, 0x00, 0x01, 0x7f, 0x60, 0x02, 0x7f, 0x7f, 0x00, 0x60, 0x00, 0x00]));
    let mut imports = vec![0x03];
    for (module, field) in [("lsc:print", "write"), ("lsc:print", "error"), ("lsc:random", "fill")] {
        imports.extend(name(module));
        imports.extend(name(field));
        imports.extend_from_slice(&[0x00, 0x01]);
    }
    out.extend(section(2, &imports));
    out.extend(section(3, &[0x02, 0x00, 0x02]));
    out.extend(section(5, &[0x01, 0x00, 0x02]));
    let mut exports = vec![0x02];
    exports.extend(name("memory"));
    exports.extend_from_slice(&[0x02, 0x00]);
    exports.extend(name("main"));
    exports.extend_from_slice(&[0x00, 0x03]);
    out.extend(section(7, &exports));
    // main: one i32 local, the loop's count.
    let mut main = vec![0x01, 0x01, 0x7f, 0x41, 0x00, 0x41, 0x00, 0x41];
    main.extend(sleb128(i64::from(pad)));
    main.extend_from_slice(&[0xfc, 0x0b, 0x00]);
    // loop: fill 65,536 bytes at 0; count += 1; br_if 0 while count < loops.
    main.extend_from_slice(&[0x03, 0x40, 0x41, 0x00, 0x41, 0x00, 0x41, 0x80, 0x80, 0x04, 0xfc, 0x0b, 0x00]);
    main.extend_from_slice(&[0x20, 0x00, 0x41, 0x01, 0x6a, 0x22, 0x00, 0x41]);
    main.extend(sleb128(i64::from(loops)));
    main.extend_from_slice(&[0x49, 0x0d, 0x00, 0x0b]);
    // call 4, i32.const 0, end.
    main.extend_from_slice(&[0x10, 0x04, 0x41, 0x00, 0x0b]);
    // The callee: 48,000 i64 locals (LEB128 80 f7 02), then its body.
    let mut callee = vec![0x01, 0x80, 0xf7, 0x02, 0x7e];
    match tail {
        Tail::HostCall => callee.extend(host_call(WRITE, 0, 0)),
        Tail::Fill => callee.extend_from_slice(&[0x41, 0x00, 0x41, 0x00, 0x41, 0x80, 0x20, 0xfc, 0x0b, 0x00]),
    }
    callee.push(0x0b);
    let mut code = vec![0x02];
    for body in [main, callee] {
        code.push(u8::try_from(body.len()).unwrap());
        code.extend(body);
    }
    out.extend(section(10, &code));
    out
}

/// The least `--fuel` with which `module` exits 0, searched up to `most`.
fn least_vm_fuel(module: &Path, most: u64) -> u64 {
    let ok = |fuel: u64| run_vm(module, &fuel.to_string()).unwrap().status.code() == Some(0);
    let run = run_vm(module, &most.to_string()).unwrap();
    assert_eq!(
        (run.status.code(), String::from_utf8_lossy(&run.stderr).into_owned()),
        (Some(0), String::new()),
        "{}, --fuel {most}",
        module.display()
    );
    let (mut low, mut high) = (0, most);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if ok(mid) {
            high = mid;
        } else {
            low = mid;
        }
    }
    high
}

/// Debt the VM owes at a round
/// boundary, already charged to `--fuel`'s total, settles from the next
/// round's allowance, even when nothing else is left of the total. Each
/// module's total, `exact`, is calibrated from its one- and two-loop
/// forms, which stay inside one round, and its loops and padding are set
/// so that the first round (`VM_ROUND`) ends in the callee's frame setup,
/// leaving debt, with the callee's run (a host call of no bytes, or a
/// bulk operation) still to pay: at `exact` the program finishes, and at
/// `exact - 1` it is out of fuel. `over`, how far the total is past the
/// first round, sets the debt the round leaves: with a round allowance
/// that left the debt out, the host call was answered with nothing left
/// once its run overspent, and the fill suspended and then overspent with
/// nothing left, each out of fuel.
#[test]
fn the_vm_settles_debt_across_a_round_boundary() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden_wasm");
    std::fs::create_dir_all(&dir).unwrap();
    for (tail, label, over) in [(Tail::HostCall, "host call", 841u64), (Tail::Fill, "fill", 519)] {
        let write = |pad: u32, loops: u32| {
            let module = dir.join(format!("vm-round-{}-{pad}-{loops}.wasm", label.replace(' ', "-")));
            std::fs::write(&module, boundary_module(pad, loops, tail)).unwrap();
            module
        };
        let one = least_vm_fuel(&write(0, 1), 1 << 20);
        let per_loop = least_vm_fuel(&write(0, 2), 1 << 20) - one;
        // The total sits `over` past the first round.
        let exact = VM_ROUND + over;
        let loops = (exact - one) / per_loop + 1;
        let pad = exact - one - (loops - 1) * per_loop;
        eprintln!("{label}: one loop {one}, per loop {per_loop}, {loops} loops, pad {pad}");
        let module = write(u32::try_from(pad * 16).unwrap(), u32::try_from(loops).unwrap());
        let run = run_vm(&module, &exact.to_string()).unwrap();
        assert_eq!(
            (run.status.code(), String::from_utf8_lossy(&run.stderr).into_owned()),
            (Some(0), String::new()),
            "{label}, --fuel {exact}"
        );
        let short = (exact - 1).to_string();
        let run = run_vm(&module, &short).unwrap();
        assert_eq!(
            (run.status.code(), String::from_utf8_lossy(&run.stderr).into_owned()),
            (Some(124), format!("{VM_MARKER}the module ran out of fuel: {short}\n")),
            "{label}, --fuel {short}"
        );
    }
}

/// The runner takes `--fuel <n>` and one path; another flag, an empty
/// argument or a second path is a usage error, status 2, and runs nothing,
/// as is a `--fuel` without a count it can read, with its own line. With
/// no `--fuel`, a run is unbounded.
#[test]
fn the_vm_runner_refuses_an_unknown_flag_or_a_second_path() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden_wasm");
    std::fs::create_dir_all(&dir).unwrap();
    let mut body = host_call(WRITE, 0, 1);
    body.extend_from_slice(&[0x41, 0x00]);
    let module = dir.join("vm-usage.wasm");
    std::fs::write(&module, host_module(None, &body)).unwrap();
    let usage = "usage: lsc run lib/wasm/harness/run -- [--fuel <n>] <module.wasm>\n";
    let cases: Vec<Vec<std::ffi::OsString>> = vec![
        vec!["--fule".into(), "10".into(), module.clone().into()],
        vec![module.clone().into(), "--verbose".into()],
        vec![module.clone().into(), module.clone().into()],
        // A flag alone: only the flag check refuses it (without that check
        // it is taken as the path, status 125).
        vec!["--verbose".into()],
        // A flag beside one path, which the second-path check alone would
        // refuse too.
        vec!["--fule".into(), module.clone().into()],
        vec![module.clone().into(), "-v".into()],
        vec![],
        // An empty argument before the module: only the empty-argument
        // check refuses it (without that check it is taken as the path,
        // which leaves the path empty, so the module runs, status 0).
        vec!["".into(), module.clone().into()],
        // An empty argument after the module, and after `--fuel <n>`.
        vec![module.clone().into(), "".into()],
        vec!["--fuel".into(), "10".into(), "".into(), module.clone().into()],
    ];
    let refused = |args: &[std::ffi::OsString], stderr: &str| {
        let mut command = Command::new(vm());
        command.args(args).stdin(Stdio::null());
        let run = cpu_limit::run(&mut command, VM_LIMIT).unwrap();
        assert_eq!(
            (run.status.code(), run.stdout.as_slice(), String::from_utf8_lossy(&run.stderr).as_ref()),
            (Some(2), &b""[..], stderr),
            "{args:?}"
        );
    };
    for args in cases {
        refused(&args, usage);
    }
    // `--fuel` with a count that is negative, not a number, too big for an
    // int, empty or missing: its own line, status 2, and nothing run. With
    // no `n < 0` check, `-1` would be an unbounded run.
    let takes_a_count = "wasm run: --fuel takes a count\n";
    for count in ["-1", "ten", "99999999999999999999999", ""] {
        refused(&["--fuel".into(), count.into(), module.clone().into()], takes_a_count);
        refused(&[module.clone().into(), "--fuel".into(), count.into()], takes_a_count);
    }
    refused(&[module.clone().into(), "--fuel".into()], takes_a_count);
    // With no `--fuel` the run is unbounded: its host call's byte goes out
    // and it returns 0.
    let mut command = Command::new(vm());
    command.arg(&module).stdin(Stdio::null());
    let run = cpu_limit::run(&mut command, VM_LIMIT).unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(run.stdout, vec![0u8; 1]);
    assert!(run.stderr.is_empty(), "{}", String::from_utf8_lossy(&run.stderr));
}

/// A module that imports `write` as the type `import_type` (a type's
/// encoding, from its `0x60`) and holds "abc" at 0 of its one page, with a
/// `main` of body `main`.
fn typed_write_module(import_type: &[u8], main: &[u8]) -> Vec<u8> {
    let mut out = b"\0asm\x01\0\0\0".to_vec();
    // Types: 0 () -> i32 for `main`, 1 the import's.
    let mut types = vec![0x02, 0x60, 0x00, 0x01, 0x7f];
    types.extend_from_slice(import_type);
    out.extend(section(1, &types));
    let mut imports = vec![0x01];
    imports.extend(name("lsc:print"));
    imports.extend(name("write"));
    imports.extend_from_slice(&[0x00, 0x01]);
    out.extend(section(2, &imports));
    out.extend(section(3, &[0x01, 0x00]));
    out.extend(section(5, &[0x01, 0x00, 0x01]));
    let mut exports = vec![0x02];
    exports.extend(name("memory"));
    exports.extend_from_slice(&[0x02, 0x00]);
    exports.extend(name("main"));
    exports.extend_from_slice(&[0x00, 0x01]);
    out.extend(section(7, &exports));
    let mut function = vec![0x00];
    function.extend_from_slice(main);
    function.push(0x0b);
    let mut code = vec![0x01, u8::try_from(function.len()).unwrap()];
    code.extend(function);
    out.extend(section(10, &code));
    // Active, memory 0, at `i32.const 0`: "abc".
    out.extend(section(11, &[0x01, 0x00, 0x41, 0x00, 0x0b, 0x03, b'a', b'b', b'c']));
    out
}

/// `f64.const x`.
fn f64_const(x: f64) -> Vec<u8> {
    let mut out = vec![0x44];
    out.extend_from_slice(&x.to_le_bytes());
    out
}

/// `v` as signed LEB128, as `i32.const` and `i64.const` take it.
fn sleb128(mut v: i64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if (v == 0 && byte & 0x40 == 0) || (v == -1 && byte & 0x40 != 0) {
            out.push(byte);
            return out;
        }
        out.push(byte | 0x80);
    }
}

/// `f32.const x`.
fn f32_const(x: f32) -> Vec<u8> {
    let mut out = vec![0x43];
    out.extend_from_slice(&x.to_le_bytes());
    out
}

/// An import declared with float params or a float result runs as host.mjs
/// runs it: each argument is read with `>>> 0` (truncated toward 0, modulo
/// 2^32, NaN and the infinities 0), and the result, `undefined`, is NaN
/// (V8's canonical bits). An i64 or a reference param or result, or more
/// than one result, is the runner's own refusal at load, 125,
/// where node runs the module and fails at the call with an uncaught
/// TypeError, status 1, or runs the call its own way.
#[test]
fn the_vm_takes_imports_of_other_types_as_host_mjs_does() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden_wasm");
    std::fs::create_dir_all(&dir).unwrap();
    let node = node_available();
    let call_then_0 = |args: Vec<u8>| {
        let mut body = args;
        body.extend_from_slice(&[0x10, 0x00, 0x41, 0x00]);
        body
    };
    // (f64, f64) -> (): `write(4294967297.7, 2.9)` is `write(1, 2)`, "bc".
    let f64_params = [0x60, 0x02, 0x7c, 0x7c, 0x00];
    let mut args = f64_const(4294967297.7);
    args.extend(f64_const(2.9));
    // (f32, f32) -> (): `write(1.5, 2.5)` is `write(1, 2)`, "bc".
    let f32_params = [0x60, 0x02, 0x7d, 0x7d, 0x00];
    let mut f32_args = f32_const(1.5);
    f32_args.extend(f32_const(2.5));
    // `write(-4294967295.5, 2.0)`: truncated toward 0, -4294967295, which
    // is 1 modulo 2^32 (`floor` would give 0), so "bc".
    let mut negative_args = f64_const(-4294967295.5);
    negative_args.extend(f64_const(2.0));
    // `write(NaN, 3.0)` and `write(inf, 3.0)`: each pointer is 0, so "abc".
    let mut nan_args = f64_const(f64::NAN);
    nan_args.extend(f64_const(3.0));
    let mut inf_args = f64_const(f64::INFINITY);
    inf_args.extend(f64_const(3.0));
    // (i32, i32) -> f32: `main` gives whether all the result's bits are the
    // canonical NaN's, 0x7fc00000 (`i32.reinterpret_f32`, `i32.eq`): 1.
    let f32_result = [0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7d];
    let mut f32_bits = vec![0x41, 0x00, 0x41, 0x00, 0x10, 0x00, 0xbc, 0x41];
    f32_bits.extend(sleb128(0x7fc0_0000));
    f32_bits.push(0x46);
    // (i32, i32) -> f64: the same against 0x7ff8000000000000
    // (`i64.reinterpret_f64`, `i64.eq`): 1.
    let f64_result = [0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7c];
    let mut f64_bits = vec![0x41, 0x00, 0x41, 0x00, 0x10, 0x00, 0xbd, 0x42];
    f64_bits.extend(sleb128(0x7ff8_0000_0000_0000));
    f64_bits.push(0x51);
    let wrote = |bytes: &[u8]| (Some(0), bytes.to_vec(), String::new());
    for (label, import_type, main, want) in [
        ("f64-params", &f64_params[..], call_then_0(args), wrote(b"bc")),
        ("f64-negative", &f64_params[..], call_then_0(negative_args), wrote(b"bc")),
        ("f64-nan", &f64_params[..], call_then_0(nan_args), wrote(b"abc")),
        ("f64-inf", &f64_params[..], call_then_0(inf_args), wrote(b"abc")),
        ("f32-params", &f32_params[..], call_then_0(f32_args), wrote(b"bc")),
        ("f32-result", &f32_result[..], f32_bits, (Some(1), Vec::new(), String::new())),
        ("f64-result", &f64_result[..], f64_bits, (Some(1), Vec::new(), String::new())),
    ] {
        let path = dir.join(format!("vm-import-{label}.wasm"));
        std::fs::write(&path, typed_write_module(import_type, &main)).unwrap();
        let (vm_run, node_run) = under_both(&path, node);
        assert_eq!(seen(&vm_run), want, "{label}, the VM");
        if let Some(node_run) = node_run {
            assert_eq!(seen(&node_run), want, "{label}, host.mjs");
        }
    }
    // Every other type is refused at load, the runner's own choice, with
    // one line; node loads each and fails at the call (an uncaught
    // TypeError, status 1, no marker) or runs it its own way, as
    // `node_gives` says: a reference param is 0 to `>>> 0`, so `write(null, 2)` writes
    // "ab", and an externref result takes `undefined`.
    let refused = format!(
        "{VM_MARKER}the module did not load: the module imports lsc:print write with a type this host does not take\n"
    );
    let fails = None;
    let writes_ab = Some((Some(0), b"ab".to_vec(), String::new()));
    let runs = Some((Some(0), Vec::new(), String::new()));
    // `i32.const 0`, `i32.const 0`, the call, then `drop` of its result.
    let call_and_drop = vec![0x41, 0x00, 0x41, 0x00, 0x10, 0x00, 0x1a, 0x41, 0x00];
    for (label, import_type, main, node_gives) in [
        // (i64, i64) -> (), called with 0 and 3.
        (
            "i64-params",
            vec![0x60, 0x02, 0x7e, 0x7e, 0x00],
            call_then_0(vec![0x42, 0x00, 0x42, 0x03]),
            fails.clone(),
        ),
        // (funcref, i32) -> (), called with `ref.null func` and 2.
        (
            "funcref-param",
            vec![0x60, 0x02, 0x70, 0x7f, 0x00],
            call_then_0(vec![0xd0, 0x70, 0x41, 0x02]),
            writes_ab.clone(),
        ),
        // (externref, i32) -> (), called with `ref.null extern` and 2.
        (
            "externref-param",
            vec![0x60, 0x02, 0x6f, 0x7f, 0x00],
            call_then_0(vec![0xd0, 0x6f, 0x41, 0x02]),
            writes_ab,
        ),
        // (i32, i32) -> funcref and -> externref, called and dropped.
        ("funcref-result", vec![0x60, 0x02, 0x7f, 0x7f, 0x01, 0x70], call_and_drop.clone(), fails.clone()),
        ("externref-result", vec![0x60, 0x02, 0x7f, 0x7f, 0x01, 0x6f], call_and_drop, runs),
        // (i32, i32) -> (i32, i32), called and both results dropped.
        (
            "two-results",
            vec![0x60, 0x02, 0x7f, 0x7f, 0x02, 0x7f, 0x7f],
            vec![0x41, 0x00, 0x41, 0x00, 0x10, 0x00, 0x1a, 0x1a, 0x41, 0x00],
            fails,
        ),
    ] {
        let path = dir.join(format!("vm-import-{label}.wasm"));
        std::fs::write(&path, typed_write_module(&import_type, &main)).unwrap();
        let (vm_run, node_run) = under_both(&path, node);
        assert_eq!(seen(&vm_run), (Some(125), Vec::new(), refused.clone()), "{label}, the VM");
        let Some(node_run) = node_run else { continue };
        let (status, stdout, stderr) = seen(&node_run);
        match &node_gives {
            Some(want) => assert_eq!(&(status, stdout, stderr), want, "{label}, host.mjs"),
            None => {
                assert_eq!((status, stdout), (Some(1), Vec::new()), "{label}, host.mjs: {stderr}");
                assert!(
                    stderr.contains("TypeError") && !stderr.contains(VM_MARKER),
                    "{label}, host.mjs: {stderr}"
                );
            }
        }
    }
}

/// Each name tests/wasm/vm_slow.txt lists is a program of the list, once.
#[test]
fn the_vm_slow_list_names_listed_programs_once() {
    let listed = listed();
    let mut seen = std::collections::HashSet::new();
    for name in vm_slow() {
        assert!(listed.contains(&name), "tests/wasm/vm_slow.txt lists `{name}`, which programs.txt doesn't");
        assert!(seen.insert(name.clone()), "tests/wasm/vm_slow.txt lists `{name}` twice");
    }
}

/// Each listed name is a program of tests/programs, once.
#[test]
fn the_list_names_each_program_once() {
    let names = listed();
    assert!(!names.is_empty(), "tests/wasm/programs.txt lists no program");
    let mut seen = std::collections::HashSet::new();
    for name in &names {
        assert!(seen.insert(name.clone()), "tests/wasm/programs.txt lists `{name}` twice");
        let path = root().join("tests/programs").join(format!("{name}.lsc"));
        assert!(
            path.is_file(),
            "tests/wasm/programs.txt lists `{name}`, and {} is not there",
            path.display()
        );
    }
}

/// How many tests share the list, as tests/golden.rs's `SHARDS`: each
/// takes every `SHARDS`th name, so nextest runs them at once and our CI's
/// partition can put them on different runners.
const SHARDS: usize = 3;

#[test]
fn listed_programs_on_node_and_vm_shard_0() {
    listed_programs_print_expected_output(0);
}

#[test]
fn listed_programs_on_node_and_vm_shard_1() {
    listed_programs_print_expected_output(1);
}

#[test]
fn listed_programs_on_node_and_vm_shard_2() {
    listed_programs_print_expected_output(2);
}

/// Each listed program of shard `shard` builds with `--target wasm32`,
/// runs under node and under the VM, and prints what its `// expect:` lines
/// say, with its `// exit:` status; the VM's output and status are node's.
fn listed_programs_print_expected_output(shard: usize) {
    let node = node_available();
    if !node {
        eprintln!("golden_wasm: `node` is not on PATH, so the wasm32 programs run under the VM alone");
    }
    // Built before the workers start, so a failed build fails once.
    vm();
    let slow = vm_slow();
    let out_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden_wasm");
    std::fs::create_dir_all(&out_dir).unwrap();
    let names: Vec<String> = listed().into_iter().skip(shard).step_by(SHARDS).collect();
    // A worker pool sized to the box, at most 16 and the jobs the job scheduler
    // reserved, as tests/golden.rs's `run_in_parallel` sizes its own.
    let workers = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(16)
        .min(pick_jobs::reserved_jobs())
        .max(1);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failures: std::sync::Mutex<Vec<(usize, String)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(name) = names.get(index) else { break };
                    let outcome = {
                        let _slot = pick_jobs::run_slot();
                        check_one(name, &out_dir, node, slow.contains(name))
                    };
                    if let Some(message) = outcome {
                        failures.lock().unwrap().push((index, message));
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort_by_key(|(index, _)| *index);
    let messages: Vec<String> = failures.into_iter().map(|(_, message)| message).collect();
    assert!(messages.is_empty(), "\n{}", messages.join("\n\n"));
}

/// Builds program `name` into `out_dir`, runs it under node when `node`
/// and under the VM, and says how either differs from its `// expect:` and
/// `// exit:` lines, or the VM from node, or `None`. A program the VM runs
/// too slowly yet, `slow` (tests/wasm/vm_slow.txt), runs there to
/// `VM_SLOW_FUEL`, and must have printed the start of node's output by then.
fn check_one(name: &str, out_dir: &Path, node: bool, slow: bool) -> Option<String> {
    let path = root().join("tests/programs").join(format!("{name}.lsc"));
    let source = std::fs::read_to_string(&path).unwrap();
    let module = out_dir.join(format!("{name}.wasm"));
    let build = within_limit(
        Command::new(lsc_test_compiler::path())
            .args(["build", "--dev", "--target", "wasm32"])
            .arg(&path)
            .arg("-o")
            .arg(&module),
        &path,
    );
    if !build.status.success() {
        return Some(format!("{name}: the wasm32 build failed:\n{}", String::from_utf8_lossy(&build.stderr)));
    }
    let expected = directive(&source, "expect");
    let want_status = directive(&source, "exit").first().map(|s| s.parse::<i32>().unwrap()).unwrap_or(0);
    let mut failures = Vec::new();
    let node_run = if node {
        let host = root().join("tests/wasm/host.mjs");
        let run = within_limit(Command::new("node").arg(&host).arg(&module).stdin(Stdio::null()), &path);
        // The host's own failure (a module that didn't load) or a trap fails
        // a listed program, whatever status it gives (tests/wasm/host.mjs).
        if let Some(message) = differs(&run, "host.mjs: ", &expected, want_status) {
            failures.push(format!("{name}: under node: {message}"));
        }
        Some(run)
    } else {
        None
    };
    let vm_run = match run_vm(&module, if slow { VM_SLOW_FUEL } else { VM_FUEL }) {
        Ok(run) => run,
        Err(error) => {
            failures.push(format!("{name}: under the VM: {error}"));
            return Some(failures.join("\n"));
        }
    };
    if slow {
        // Node's output, else the `// expect:` lines', as bytes.
        let whole = match &node_run {
            Some(run) => run.stdout.clone(),
            None => expected.iter().map(|line| format!("{line}\n")).collect::<String>().into_bytes(),
        };
        let out_of_fuel = format!("{VM_MARKER}the module ran out of fuel: {VM_SLOW_FUEL}\n");
        let ended =
            vm_run.status.code() == Some(want_status) && vm_run.stderr.is_empty() && vm_run.stdout == whole;
        let stopped = vm_run.status.code() == Some(124)
            && String::from_utf8_lossy(&vm_run.stderr) == out_of_fuel
            && whole.starts_with(&vm_run.stdout);
        if !ended && !stopped {
            failures.push(format!(
                "{name}: under the VM, to {VM_SLOW_FUEL} fuel (tests/wasm/vm_slow.txt): exit {:?}, stdout {:?}, stderr {:?}; node's stdout {:?}",
                vm_run.status.code(),
                String::from_utf8_lossy(&vm_run.stdout),
                String::from_utf8_lossy(&vm_run.stderr),
                String::from_utf8_lossy(&whole)
            ));
        }
        return if failures.is_empty() { None } else { Some(failures.join("\n")) };
    }
    if let Some(message) = differs(&vm_run, VM_MARKER, &expected, want_status) {
        failures.push(format!("{name}: under the VM: {message}"));
    }
    // Byte for byte as node, standard error too, which the `// expect:`
    // lines don't hold.
    if let Some(node_run) = node_run
        && failures.is_empty()
        && (vm_run.stdout != node_run.stdout
            || vm_run.stderr != node_run.stderr
            || vm_run.status.code() != node_run.status.code())
    {
        failures.push(format!(
            "{name}: the VM differs from node:\n  node: exit {:?}, stdout {:?}, stderr {:?}\n  VM:   exit {:?}, stdout {:?}, stderr {:?}",
            node_run.status.code(),
            String::from_utf8_lossy(&node_run.stdout),
            String::from_utf8_lossy(&node_run.stderr),
            vm_run.status.code(),
            String::from_utf8_lossy(&vm_run.stdout),
            String::from_utf8_lossy(&vm_run.stderr)
        ));
    }
    if failures.is_empty() { None } else { Some(failures.join("\n")) }
}

/// How `run` differs from the `// expect:` lines `expected` and the status
/// `want_status`, or `None`. A line on standard error with the runner's own
/// `marker` (a module that didn't load, a trap, the VM's fuel spent) fails
/// whatever status it gives.
fn differs(
    run: &std::process::Output,
    marker: &str,
    expected: &[String],
    want_status: i32,
) -> Option<String> {
    let stderr = String::from_utf8_lossy(&run.stderr);
    if stderr.contains(marker) {
        return Some(stderr.into_owned());
    }
    let stdout = String::from_utf8_lossy(&run.stdout);
    let actual: Vec<&str> = stdout.lines().collect();
    if actual != expected || run.status.code() != Some(want_status) {
        return Some(format!(
            "expected {expected:?} (exit {want_status}), got {actual:?} (exit {:?})\nstderr: {stderr}",
            run.status.code()
        ));
    }
    None
}

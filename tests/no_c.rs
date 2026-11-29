//! No C: no C, header or Objective-C file outside the paths listed
//! below, and on arm64 macOS no program imports anything from libSystem: its threads are raw Mach
//! threads. runtime/boot-aarch64.s is assembly, not C, and moves with the bare-metal track.
//!
//! A program that names `keychain` links Apple's Security and
//! CoreFoundation frameworks, a temporary, tracked exception to the Oct 11
//! ruling of no foreign code, macOS included, and imports what
//! runtime/keychain.lsc declares, the three pthread calls that start its
//! own thread among them, until the unit's foreign calls are removed.
//! The checks that read the Rust lsc's sources (its `-framework` list, and
//! its IR for a link of the C library on Linux) went with those sources.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};

/// The extensions of C, C headers, Objective-C and C++.
const EXTENSIONS: [&str; 6] = ["c", "h", "m", "mm", "cc", "cpp"];

/// C that no LightScript program contains or calls: tests/no_c/listed,
/// one repository path a line, skipping `#` comment lines and blank lines.
fn not_in_programs() -> Vec<String> {
    let path = root().join("tests/no_c/listed");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(String::from)
        .collect()
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Each file under `dir` with one of `EXTENSIONS`, relative to the
/// repository, skipping `target/` and every hidden folder (`.git`,
/// `.claude/worktrees`). A walk, not `git ls-files`: a CI run
/// folder has no `.git` (tests/compiler_lsc2_n6.rs).
fn walk(dir: &Path, relative: &Path, files: &mut Vec<String>) {
    for item in std::fs::read_dir(dir).unwrap() {
        let item = item.unwrap();
        let name = item.file_name().to_string_lossy().to_string();
        let path = relative.join(&name);
        if item.file_type().unwrap().is_dir() {
            if !name.starts_with('.') && name != "target" {
                walk(&item.path(), &path, files);
            }
        } else if path.extension().is_some_and(|e| EXTENSIONS.contains(&e.to_string_lossy().as_ref())) {
            files.push(path.to_string_lossy().to_string());
        }
    }
}

#[test]
fn no_c_file_is_left_but_the_listed_ones() {
    let mut files = Vec::new();
    walk(&root(), Path::new(""), &mut files);
    files.sort();
    let listed = not_in_programs();
    let unlisted: Vec<&String> = files.iter().filter(|file| !listed.contains(file)).collect();
    assert!(unlisted.is_empty(), "C outside the listed paths: {unlisted:?}");
    // A listed file that is gone leaves the list too, so it cannot come back
    // unseen.
    let gone: Vec<&String> = listed.iter().filter(|path| !files.contains(path)).collect();
    assert!(gone.is_empty(), "listed but not in the tree; take them off the list: {gone:?}");
}

/// On arm64 macOS a program imports nothing from libSystem,
/// whatever runtime units it links: files, locks, watches, processes, the
/// environment, TCP and Unix sockets, name lookups, signals, tasks, the
/// clock and random bytes. Its threads are raw Mach threads, so the signal
/// thread, the readiness thread, the workers and the I/O threads take none
/// of libSystem's. `nm -u` lists what a Mach-O imports; a symbol that
/// clang's optimizer calls, as Clang 21 calls `strlen` for a loop that
/// counts up to a NUL, shows there too, and runtime/copy.lsc defines each.
/// dyld still loads libSystem, but no code of a program calls it.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn no_program_imports_from_libsystem_on_macos() {
    use std::process::Command;
    /// Waits on signals beside a task that reads stdin, as tests/m13.rs's
    /// watcher does, and starts a process: the signal thread, the
    /// readiness thread, the workers and the I/O threads all start.
    const THREADS: &str = "\
fn watch[signals, log]():
  sig <= signals.next()
  print(sig ?: \"stopped\")

fn main[signals, clock, task, stdio, proc, log]():
  watcher = task watch()
  chunk <= stdio.input.read(max: 16)
  print(if chunk is null: \"end\" else: \"read\")
  <= clock.sleepMs(10)
  signals.stop()
  <= watcher
  p <= proc.start(\"/usr/bin/true\", args: [])
  if p is Process:
    code <= p.wait()
    if code is int: print(code)
";
    const PROGRAMS: [&str; 22] = [
        "tests/programs/hello.lsc",
        "tests/programs/files.lsc",
        "tests/programs/file-lock.lsc",
        "tests/programs/fs-make-atomic.lsc",
        "tests/programs/net-only-path.lsc",
        "tests/programs/processes.lsc",
        "tests/programs/process-environment.lsc",
        "tests/programs/process-force-kill.lsc",
        "tests/programs/process-large-read.lsc",
        "tests/programs/unix-sockets.lsc",
        "tests/programs/m25-unix-socket.lsc",
        "tests/programs/listen-zero-port.lsc",
        "tests/programs/tasks-fanout.lsc",
        "tests/programs/m25-tasks-and-authority.lsc",
        "tests/programs/args-executable.lsc",
        "tests/programs/random-secret.lsc",
        "tests/programs/clock-mono.lsc",
        "tests/bounded_waits/signals.lsc",
        "tests/bounded_waits/sockets.lsc",
        "tests/bounded_waits/lookup.lsc",
        "tests/bounded_waits/watch.lsc",
        "tests/bounded_waits/process.lsc",
    ];
    let dir = std::env::temp_dir().join(format!("lsc-no-c-imports-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let threads = dir.join("threads.lsc");
    std::fs::write(&threads, THREADS).unwrap();
    let mut sources = vec![threads];
    sources.extend(PROGRAMS.iter().map(|program| root().join(program)));
    let mut imports = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        let out = dir.join(format!("program-{index}"));
        let built = Command::new(lsc_test_compiler::path())
            .current_dir(root())
            .args(["build", "--dev"])
            .arg(source)
            .arg("-o")
            .arg(&out)
            .output()
            .unwrap();
        let shown = source.display();
        assert!(built.status.success(), "{shown}: {}", String::from_utf8_lossy(&built.stderr));
        let nm = Command::new("nm").arg("-u").arg(&out).output().unwrap();
        assert!(nm.status.success(), "nm -u {shown}: {}", String::from_utf8_lossy(&nm.stderr));
        for symbol in String::from_utf8(nm.stdout).unwrap().lines().map(str::trim) {
            if !symbol.is_empty() {
                imports.push(format!("{shown}: {symbol}"));
            }
        }
    }
    // The threads program ends as it would with libSystem's threads.
    let ran = Command::new(dir.join("program-0")).stdin(std::process::Stdio::null()).output().unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert!(imports.is_empty(), "these import from libSystem: {imports:?}");
    assert!(ran.status.success(), "{ran:?}");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "end\nstopped\n0\n");
}

/// A program that names `keychain` imports what no other program does, the exception settled on Nov
/// 5 2026: the Security and CoreFoundation calls and constants that runtime/keychain.lsc declares,
/// and the pthread calls that start the unit's own thread, from `main` before it leaves libSystem's
/// thread state. It imports nothing else, so the exception cannot grow unseen.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn a_keychain_program_imports_only_what_its_unit_declares_on_macos() {
    let unit = std::fs::read_to_string(root().join("runtime/keychain.lsc")).unwrap();
    let declared: Vec<String> = unit
        .lines()
        .filter(|line| line.starts_with("@extern(\"") || line.trim_start().starts_with("rt.external("))
        .filter_map(|line| line.split('"').nth(1))
        .map(|name| format!("_{name}"))
        .collect();
    let dir = std::env::temp_dir().join(format!("lsc-no-c-keychain-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("main.lsc");
    let program = "fn main[keychain, args]() -> null | IoError:\n  \
                   place = args.list().get(0) ?: \"\"\n  \
                   await keychain.set(place, \"a\", \"b\")!\n  \
                   r <= keychain.get(place, \"a\")\n  \
                   print(r)\n  \
                   gone <= keychain.remove(place, \"a\")\n  \
                   print(gone)\n  \
                   null\n";
    std::fs::write(&source, program).unwrap();
    let out = dir.join("program");
    let built = std::process::Command::new(lsc_test_compiler::path())
        .args(["build", "--dev"])
        .arg(&source)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let nm = std::process::Command::new("nm").arg("-u").arg(&out).output().unwrap();
    assert!(nm.status.success(), "nm -u: {}", String::from_utf8_lossy(&nm.stderr));
    std::fs::remove_dir_all(&dir).ok();
    let imports: Vec<String> = String::from_utf8(nm.stdout)
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    assert!(
        imports.iter().any(|s| s == "_SecItemCopyMatching"),
        "the keychain unit is not linked: {imports:?}"
    );
    let unlisted: Vec<&String> = imports.iter().filter(|s| !declared.contains(s)).collect();
    assert!(unlisted.is_empty(), "imported, but runtime/keychain.lsc declares none of them: {unlisted:?}");
}

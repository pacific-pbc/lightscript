//! `proc.start(path, args: [...], image: bytes)`: the child runs `bytes`,
//! from a sealed memfd the runtime makes, executed as /proc/self/fd/<n>,
//! so no file name lies between the bytes the starter holds and the exec
//! (for `lsc run`'s confined
//! starts). The label is lsc's own, not public: only a function named
//! exactly `lscRunImageStart` (compiler/lsc/typer_help.lsc,
//! `imageStarter`) may give it, so each program here starts from one of
//! that name.
//!
//! 1. A start runs the bytes of a built program under a path that names
//!    no file: its arguments arrive, its status comes back, `comm` is the
//!    path's base name, `args.executable()` is the path, and the
//!    variable that carried it (`LSC_IMAGE_PATH`) is gone from its
//!    environment. /bin/false's bytes give status 1.
//! 2. Rewriting or removing the source file after its bytes were read
//!    changes nothing.
//! 3. Linux with Landlock: under `confine:` without `proc` (Landlock
//!    handles EXECUTE, and only the rule for the start's own path allows
//!    an exec), the image still runs, with the same name and path, and
//!    can run itself again by `args.executable()`.
//! 4. Bytes that begin with `#!` are refused before the start, kind
//!    `invalid`, and nothing runs.
//! 5. The checker: `image:` anywhere else (`main`, or a function of a
//!    near name) is an unexpected label whose help lists only the public
//!    labels; node refuses it by name.
//! 6. A process that a `confine:` start confined (no_new_privs with a
//!    seccomp filter), even with `proc` and with `best_effort`, is refused
//!    an image start, kind `sandbox`, and nothing runs; no_new_privs alone
//!    (`setpriv --no-new-privs`) is not.
//! 7. Branches: a narrowed `proc` (`proc.only`) is refused, kind
//!    `sandbox`; a bare-name start passes no path (`args.executable()`
//!    null); `keep_out_starter` in an image-started program keeps out its
//!    start path's folder, and with no path refuses rather than keep out
//!    "/"; and the starter holds no memfd after any start, a failed exec
//!    included (every `start_with` checks).

#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_start_image")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `lsc` in `dir`, with a cache of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// `source` as `dir/<name>`, a dev build (`print` works only there).
fn build(dir: &Path, name: &str, source: &str) -> PathBuf {
    let file = format!("{name}.lsc");
    std::fs::write(dir.join(&file), source).unwrap();
    let out = lsc(dir, &["build", "--dev", file.as_str(), "-o", name]);
    assert!(out.status.success(), "lsc build: {}\n{source}", text(&out.stderr));
    dir.join(name)
}

/// `lsc check` of `source` in `dir`, with `extra` flags.
fn checked(dir: &Path, source: &str, extra: &[&str]) -> Output {
    std::fs::write(dir.join("check.lsc"), source).unwrap();
    let mut args = vec!["check"];
    args.extend_from_slice(extra);
    args.push("check.lsc");
    lsc(dir, &args)
}

/// The program started from its bytes: its arguments, `args.executable()`,
/// its `comm` and whether `LSC_IMAGE_PATH` reached its environment.
const CHILD: &str = r#"
fn main[args, fs, env, log]() -> null | IoError:
  print(f'argv ${args.list().join(",")}')
  exe = args.executable() ?: "none"
  print(f'exe ${exe}')
  comm <= fs.readTextStrict("/proc/self/comm")
  print(f'comm ${comm!}')
  carried = env.getRaw("LSC_IMAGE_PATH")
  print(f'var ${carried is Bytes}')
  null
"#;

/// The starter: reads the source's bytes, then (by mode) rewrites or
/// removes the source, swaps in a script or bytes that are no program,
/// confines the child without `proc`, or narrows its own `proc` to the
/// start path, and starts the bytes under the start path with any extra
/// arguments, on its own terminal; then prints the status, or the start's
/// error, and last how many memfd descriptors it holds.
const STARTER: &str = r##"
fn lscRunImageStart[proc, fs, stdio](source: str, start_path: str, mode: str, extra: List<str>) -> int | IoError:
  read <= fs.readBytes(source)
  let image = read!
  if mode == "rewrite":
    await fs.writeBytes(source, "not a program".bytes())!
  if mode == "remove":
    await fs.remove(source)!
  if mode == "script":
    now image = "#!/bin/sh\necho ran\n".bytes()
  if mode == "garbage":
    now image = "no program at all".bytes()
  words = ["one", "two", ...extra]
  if mode == "confined":
    grants = proc.grantsOf(["fs", "env", "log"], best_effort: false)!
    confined <= proc.start(start_path, args: words, image: image, terminal: true, confine: grants)
    held = confined!
    return held.wait().await
  started <= proc.start(start_path, args: words, image: image, terminal: true)
  p = started!
  p.wait().await

// The descriptors this process holds on a memfd: none once a start is over.
fn memfds[fs.read]() -> int | IoError:
  names <= fs.list("/proc/self/fd")
  let count = 0
  for name in names!:
    target <= fs.readLink("/proc/self/fd/" + name)
    if target is str and target.startsWith("/memfd:"): now count = count.add(1, saturate)
  count

fn main[proc, fs, stdio, args, log]():
  given = args.list()
  source = given.get(0) ?: ""
  start_path = given.get(1) ?: ""
  mode = given.get(2) ?: ""
  extra = given.slice(3, given.length()) ?: []
  let status: int | IoError = 0
  if mode == "narrowed":
    now status = lscRunImageStart[proc.only(start_path), fs, stdio](source, start_path, mode, extra).await
  else:
    now status = lscRunImageStart(source, start_path, mode, extra).await
  if status is IoError:
    let kind = "other"
    if status is InvalidError: now kind = "invalid"
    if status is SandboxError: now kind = "sandbox"
    print(f'failed ${kind}: ${status.message}')
  else:
    print(f'status ${status}')
  held <= memfds()
  print(f'memfds ${held catch -1}')
"##;

/// The starter, run in `dir` with the source, start path and mode. It
/// says last how many memfd descriptors it holds after the start, which
/// must be none, whatever the start's end; that line is checked and cut.
fn start(dir: &Path, starter: &Path, source: &Path, start_path: &Path, mode: &str) -> String {
    start_with(dir, starter, source, start_path, mode, &[])
}

/// `start`, with `extra` arguments for the started program after its
/// "one" and "two".
fn start_with(
    dir: &Path,
    starter: &Path,
    source: &Path,
    start_path: &Path,
    mode: &str,
    extra: &[&str],
) -> String {
    let out = Command::new(starter)
        .args([source.to_str().unwrap(), start_path.to_str().unwrap(), mode])
        .args(extra)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "starter {mode}: {stdout}\n{}", text(&out.stderr));
    let kept = stdout.strip_suffix("memfds 0\n");
    assert!(kept.is_some(), "starter {mode} holds a memfd after the start, or could not tell: {stdout}");
    kept.unwrap().to_string()
}

/// The child's report for a start under `start_path`, then status 0.
fn ran_as(stdout: &str, start_path: &Path) {
    let name = start_path.file_name().unwrap().to_str().unwrap();
    let wanted = format!("argv one,two\nexe {}\ncomm {name}\n\nvar false\nstatus 0\n", start_path.display());
    assert_eq!(stdout, wanted, "the image's run");
}

fn landlock_here() -> bool {
    // SAFETY: the version query reads no memory (a null attribute of size
    // 0) and creates nothing.
    let abi = unsafe { syscall(444, std::ptr::null::<u8>(), 0usize, 1u32) };
    abi > 0
}

unsafe extern "C" {
    fn syscall(number: i64, ...) -> i64;
}

#[test]
fn an_image_runs_its_bytes_under_the_start_path() {
    let dir = fresh("runs");
    let child = build(&dir, "child", CHILD);
    let starter = build(&dir, "starter", STARTER);
    // No file has this name: the start never looks it up.
    let named = dir.join("named-prog");
    ran_as(&start(&dir, &starter, &child, &named, "plain"), &named);
    // A program's own status comes back: /bin/false's bytes, 1.
    let falsy = start(&dir, &starter, Path::new("/bin/false"), &dir.join("falsy"), "plain");
    assert_eq!(falsy, "status 1\n", "/bin/false's image");
}

#[test]
fn rewriting_or_removing_the_source_changes_nothing() {
    let dir = fresh("source");
    let built = build(&dir, "child", CHILD);
    let starter = build(&dir, "starter", STARTER);
    for mode in ["rewrite", "remove"] {
        let source = dir.join(format!("child-{mode}"));
        std::fs::copy(&built, &source).unwrap();
        // The copy keeps `built`'s mode, 0555 where `-o` is a read-only
        // link of the build cache's entry (LSC_OUTPUT_LINK=on); "rewrite"
        // writes the source in place, so it needs the owner's write bit.
        std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o755)).unwrap();
        let named = dir.join(format!("started-{mode}"));
        ran_as(&start(&dir, &starter, &source, &named, mode), &named);
    }
    assert_eq!(std::fs::read(dir.join("child-rewrite")).unwrap(), b"not a program");
    assert!(!dir.join("child-remove").exists(), "the removed source");
}

#[test]
fn a_confined_image_without_proc_runs() {
    if !landlock_here() {
        eprintln!("a_confined_image_without_proc_runs: skipped: no Landlock");
        return;
    }
    let dir = fresh("confined");
    let child = build(&dir, "child", CHILD);
    let starter = build(&dir, "starter", STARTER);
    // The own-file rule is on the start's path, so it names the file the
    // bytes came from.
    ran_as(&start(&dir, &starter, &child, &child, "confined"), &child);
}

/// A child that runs itself again by `args.executable()`: `proc.exec` of
/// that path, in its own place (a child without `proc` may exec only its
/// own file, and on Landlock before ABI 6 may not fork).
const RESTARTER: &str = r#"
fn main[args, proc, stdio, log]():
  given = args.list()
  if (given.get(0) ?: "") == "again":
    print("again ran")
    return
  exe = args.executable() ?: "none"
  print(f'exe ${exe}')
  failed <= proc.exec(exe, args: ["again"])
  print(f'exec failed: ${failed.message}')
"#;

/// The confined child keeps the rule for its own file, on the start's
/// path: without `proc` it may still run itself again, by the path
/// `args.executable()` gives.
#[test]
fn a_confined_image_without_proc_runs_itself_again() {
    if !landlock_here() {
        eprintln!("a_confined_image_without_proc_runs_itself_again: skipped: no Landlock");
        return;
    }
    let dir = fresh("restart");
    let restarter = build(&dir, "restarter", RESTARTER);
    let starter = build(&dir, "starter", STARTER);
    let out = start(&dir, &starter, &restarter, &restarter, "confined");
    let wanted = format!("exe {}\nagain ran\nstatus 0\n", restarter.display());
    assert_eq!(out, wanted, "the confined image's restart");
}

/// Unconfined, it starts itself confined with `proc`; confined, it tries
/// an image start of its own bytes, which the runtime refuses.
const NESTED: &str = r#"
fn lscRunImageStart[proc, fs, stdio](me: str) -> int | IoError:
  read <= fs.readBytes(me)
  image = read!
  started <= proc.start(me, args: ["inner"], image: image, terminal: true)
  p = started!
  p.wait().await

fn main[proc, fs, stdio, args, log]():
  given = args.list()
  me = args.executable() ?: ""
  word = given.get(0) ?: ""
  if word == "inner":
    print("inner ran")
    return
  if word == "confined":
    status <= lscRunImageStart(me)
    if status is IoError:
      print(f'refused sandbox ${status is SandboxError}: ${status.message}')
    else:
      print(f'inner status ${status}')
    return
  for best in [false, true]:
    grants = proc.grantsOf(["fs", "proc", "log"], best_effort: best)
    if grants is IoError:
      print(f'grants ${grants.message}')
      return
    started <= proc.start(me, args: ["confined"], terminal: true, confine: grants)
    if started is IoError:
      print(f'outer failed ${started.message}')
      return
    status <= started.wait()
    if status is int: print(f'outer status ${status}')
"#;

#[test]
fn a_confined_process_is_refused_an_image_start() {
    if !landlock_here() {
        eprintln!("a_confined_process_is_refused_an_image_start: skipped: no Landlock");
        return;
    }
    let dir = fresh("nested");
    let nested = build(&dir, "nested", NESTED);
    let out = Command::new(&nested).current_dir(&dir).stdin(Stdio::null()).output().unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}\n{}", text(&out.stderr));
    // Once without and once with `best_effort`: each refused.
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 4, "{stdout}");
    for pair in lines.chunks(2) {
        assert!(pair[0].starts_with("refused sandbox true: "), "{stdout}");
        assert!(
            pair[0].contains("image: a start from bytes is refused in a process that is already confined"),
            "{stdout}"
        );
        assert_eq!(pair[1], "outer status 0", "{stdout}");
    }
    assert!(!stdout.contains("inner ran"), "the image ran confined: {stdout}");
}

/// no_new_privs alone, where the kernel takes seccomp filters (as
/// the sandbox's `setpriv --no-new-privs` runs jobs), is no confinement of
/// ours: the image start runs.
#[test]
fn no_new_privs_alone_is_not_refused() {
    let setpriv = ["/usr/bin/setpriv", "/bin/setpriv"].into_iter().map(Path::new).find(|p| p.is_file());
    let Some(setpriv) = setpriv else {
        eprintln!("no_new_privs_alone_is_not_refused: skipped: no setpriv");
        return;
    };
    let dir = fresh("nnp");
    let child = build(&dir, "child", CHILD);
    let starter = build(&dir, "starter", STARTER);
    let named = dir.join("nnp-prog");
    let out = Command::new(setpriv)
        .arg("--no-new-privs")
        .arg(&starter)
        .args([child.to_str().unwrap(), named.to_str().unwrap(), "plain"])
        .current_dir(&dir)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}\n{}", text(&out.stderr));
    let kept = stdout.strip_suffix("memfds 0\n").unwrap_or_else(|| panic!("a memfd held: {stdout}"));
    ran_as(kept, &named);
}

/// A start under a narrowed `proc` (`proc.only` of the very start path)
/// is refused, kind `sandbox`: `proc.only` allows programs by path, which
/// no longer says what runs.
#[test]
fn a_narrowed_proc_is_refused_an_image_start() {
    let dir = fresh("narrowed");
    let child = build(&dir, "child", CHILD);
    let starter = build(&dir, "starter", STARTER);
    let out = start(&dir, &starter, &child, &dir.join("narrow-prog"), "narrowed");
    assert!(out.starts_with("failed sandbox: "), "{out}");
    assert!(out.contains("image: a start from bytes needs the whole `proc` capability"), "{out}");
    assert!(!out.contains("argv"), "the image ran: {out}");
}

/// A start by a bare name looks nothing up and passes no path: the child
/// has no `LSC_IMAGE_PATH`, and `args.executable()` is null.
#[test]
fn a_bare_name_image_start_passes_no_path() {
    let dir = fresh("bare");
    let child = build(&dir, "child", CHILD);
    let starter = build(&dir, "starter", STARTER);
    let out = start(&dir, &starter, &child, Path::new("bare-prog"), "plain");
    assert_eq!(out, "argv one,two\nexe none\ncomm bare-prog\n\nvar false\nstatus 0\n", "the bare start");
}

/// A start whose exec fails after the memfd was made (bytes that are no
/// program: ENOEXEC) leaves no memfd open either (`start_with` checks).
#[test]
fn a_failed_exec_leaves_no_memfd() {
    let dir = fresh("garbage");
    let child = build(&dir, "child", CHILD);
    let starter = build(&dir, "starter", STARTER);
    let out = start(&dir, &starter, &child, &dir.join("garbage-prog"), "garbage");
    assert!(out.starts_with("failed other: "), "{out}");
    assert!(out.contains("ENOEXEC"), "{out}");
}

/// An image-started program that makes a confined start with
/// `keep_out_starter`: each argument after "one" and "two" is a file the
/// confined child (/bin/sh) makes, and the program says its status.
const KEEPER: &str = r#"
fn main[proc, args, stdio, log]():
  given = args.list()
  made = proc.grantsOf(["fs", "proc", "log"], best_effort: false)
  if made is IoError:
    print(f'grants ${made.message}')
    return
  kept = proc.Grants(...made, keep_out_starter: true)
  for file in given.slice(2, given.length()) ?: []:
    started <= proc.start("/bin/sh", args: ["-c", ": > \"$1\"", "sh", file], terminal: true, confine: kept)
    if started is IoError:
      print(f'start failed: ${started.message}')
    else:
      status <= started.wait()
      if status is int: print(f'made ${status}')
"#;

/// `keep_out_starter` in a program started from an image keeps out the
/// folder of the path its starter gave (`LSC_IMAGE_PATH`), not "/"; with
/// no path (a bare name) the confined start is refused rather than keep
/// out "/".
#[test]
fn keep_out_starter_in_an_image_started_program() {
    if !landlock_here() {
        eprintln!("keep_out_starter_in_an_image_started_program: skipped: no Landlock");
        return;
    }
    let dir = fresh("keepout");
    let keeper = build(&dir, "keeper", KEEPER);
    let starter = build(&dir, "starter", STARTER);
    let sub = dir.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let inside = sub.join("made.txt");
    // Beside the kept-out folder, not in a folder on its way: Landlock
    // keeps a folder out by granting the folders beside each one on its
    // way, so a file directly in `dir` is out of reach too.
    let other = dir.join("other");
    std::fs::create_dir_all(&other).unwrap();
    let outside = other.join("made.txt");
    let files = [inside.to_str().unwrap(), outside.to_str().unwrap()];
    let out = start_with(&dir, &starter, &keeper, &sub.join("keeper-prog"), "plain", &files);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "{out}");
    assert_ne!(lines[0], "made 0", "a write in the kept-out folder: {out}");
    assert!(lines[0].starts_with("made "), "{out}");
    assert_eq!(lines[1], "made 0", "a write outside it: {out}");
    assert_eq!(lines[2], "status 0", "{out}");
    assert!(!inside.exists(), "the kept-out folder was written");
    assert!(outside.exists(), "the write outside the kept-out folder");
    std::fs::remove_file(&outside).unwrap();
    // A bare name: no path, so the keep-out has no folder, and refuses.
    let bare = start_with(&dir, &starter, &keeper, Path::new("keeper-prog"), "plain", &files);
    let lines: Vec<&str> = bare.lines().collect();
    assert_eq!(lines.len(), 3, "{bare}");
    assert!(lines[0].starts_with("start failed: "), "{bare}");
    assert!(lines[1].starts_with("start failed: "), "{bare}");
    assert_eq!(lines[2], "status 0", "{bare}");
    assert!(!inside.exists() && !outside.exists(), "a file was made: {bare}");
}

#[test]
fn a_script_image_is_refused_before_the_start() {
    let dir = fresh("script");
    let child = build(&dir, "child", CHILD);
    let starter = build(&dir, "starter", STARTER);
    let out = start(&dir, &starter, &child, &dir.join("script-prog"), "script");
    assert!(out.starts_with("failed invalid: "), "{out}");
    assert!(out.contains("the bytes begin with `#!`, a script"), "{out}");
    assert!(!out.contains("ran"), "the script ran: {out}");
}

#[test]
fn the_label_is_refused_outside_its_starter_and_on_node() {
    let dir = fresh("checker");
    let outside = "fn main[proc]():\n  p <= proc.start(\"/bin/true\", args: [], image: \"x\".bytes())\n  if p is Process: _ <= p.wait()\n";
    let refused = checked(&dir, outside, &[]);
    let stderr = text(&refused.stderr);
    assert!(!refused.status.success(), "image: outside its starter compiled");
    assert!(stderr.contains("unexpected argument label `image`"), "{stderr}");
    assert!(!stderr.contains("`image:`"), "the help offers image: {stderr}");
    // A near name is any other name.
    let near = "fn lscRunImageStarts[proc](image: Bytes):\n  p <= proc.start(\"/bin/true\", args: [], image: image)\n  if p is Process: _ <= p.wait()\n\nfn main[proc]():\n  await lscRunImageStarts(\"x\".bytes())\n";
    let near_out = checked(&dir, near, &[]);
    assert!(!near_out.status.success(), "image: in a near name compiled");
    assert!(
        text(&near_out.stderr).contains("unexpected argument label `image`"),
        "{}",
        text(&near_out.stderr)
    );
    let inside = "fn lscRunImageStart[proc](image: Bytes):\n  p <= proc.start(\"/bin/true\", args: [], image: image)\n  if p is Process: _ <= p.wait()\n\nfn main[proc]():\n  await lscRunImageStart(\"x\".bytes())\n";
    let native = checked(&dir, inside, &[]);
    assert!(native.status.success(), "the starter's image: {}", text(&native.stderr));
    let node = checked(&dir, inside, &["--target", "node"]);
    let stderr = text(&node.stderr);
    assert!(!node.status.success(), "node took image:");
    assert!(stderr.contains("`image:` is native Linux only"), "{stderr}");
}

/// The timer's starter: one start of `big`, by `mode`: "path", its path
/// (as `lsc run` starts a kept program); "stat", a stat of it first, then
/// its path; "image", its bytes read whole between two stats whose status
/// change times must agree, then started from them (`image:`, a sealed
/// memfd), as `lsc run` starts a confined build.
const TIMED_STARTER: &str = r##"
fn lscRunImageStart[proc, fs](big: str, mode: str) -> int | IoError:
  if mode == "image":
    before <= fs.info(big)
    read <= fs.readBytes(big)
    bytes = read!
    after <= fs.info(big)
    if after!.changedNs != before!.changedNs: return 9
    imaged <= proc.start(big, args: [], image: bytes)
    return imaged!.wait().await
  if mode == "stat":
    info <= fs.info(big)
    if info is IoError: return 8
  started <= proc.start(big, args: [])
  started!.wait().await

fn main[proc, fs, args]() -> int in 0..255:
  given = args.list()
  status <= lscRunImageStart(given.get(0) ?: "", given.get(1) ?: "")
  if status is IoError: return 7
  if status >= 0 and status <= 255: return status
  6
"##;

/// What each way of starting a big program from a checked file costs: a
/// program of `size` bytes (a small lsc program with zeros after it, which
/// the loader never reads, as most of a big program's pages are never
/// touched by a short run), started 15 rounds after one to warm, each way
/// in turn so drift on the host reaches every way alike. lsc's ways, each
/// one run of the timer's starter (`TIMED_STARTER`): by path, a stat then
/// by path, and from its bytes (`image:`). And as a baseline from this
/// process: by path, and through a descriptor held open on it
/// (`/proc/self/fd/<n>`, what a start from a checked descriptor costs the
/// kernel). Printed as the median and the least per start. A measurement,
/// not an assertion: run it with `--ignored --nocapture`.
#[test]
#[ignore = "a measurement: run with --ignored --nocapture"]
fn a_big_programs_start_costs_by_the_way_it_starts() {
    let size: u64 = 200 * 1024 * 1024;
    let dir = fresh("start-cost");
    let small = build(&dir, "small", "fn main():\n  pass\n");
    let big = dir.join("big");
    {
        use std::io::Write;
        let program = std::fs::read(&small).unwrap();
        let mut file = std::fs::File::create(&big).unwrap();
        file.write_all(&program).unwrap();
        // Written, not a hole, so its pages are real ones.
        let zeros = vec![0u8; 1 << 20];
        let mut left = size - program.len() as u64;
        while left > 0 {
            let n = left.min(zeros.len() as u64) as usize;
            file.write_all(&zeros[..n]).unwrap();
            left -= n as u64;
        }
    }
    std::fs::set_permissions(&big, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(big.metadata().unwrap().len(), size);
    let starter = build(&dir, "timer", TIMED_STARTER);
    let held = std::fs::File::open(&big).unwrap();
    let held_path = {
        use std::os::fd::AsRawFd;
        format!("/proc/self/fd/{}", held.as_raw_fd())
    };
    let ways: Vec<(&str, Command)> = vec![
        ("lsc: path", {
            let mut c = Command::new(&starter);
            c.args([big.to_str().unwrap(), "path"]);
            c
        }),
        ("lsc: stat, then path", {
            let mut c = Command::new(&starter);
            c.args([big.to_str().unwrap(), "stat"]);
            c
        }),
        ("lsc: read, then image:", {
            let mut c = Command::new(&starter);
            c.args([big.to_str().unwrap(), "image"]);
            c
        }),
        ("this process: path", Command::new(&big)),
        ("this process: held descriptor", Command::new(&held_path)),
    ];
    let rounds = 15;
    let mut times: Vec<Vec<std::time::Duration>> = vec![Vec::new(); ways.len()];
    let mut ways = ways;
    for round in 0..=rounds {
        for (at, (label, command)) in ways.iter_mut().enumerate() {
            let started = std::time::Instant::now();
            let ran = command.stdin(Stdio::null()).output().unwrap();
            let took = started.elapsed();
            assert!(ran.status.success(), "{label}: {:?} {}", ran.status, text(&ran.stderr));
            if round > 0 {
                times[at].push(took);
            }
        }
    }
    drop(held);
    let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
    for ((label, _), t) in ways.iter().zip(times.iter_mut()) {
        t.sort();
        println!(
            "big program start cost ({} MiB): {label}: median {:.2} ms, least {:.2} ms ({rounds} rounds)",
            size >> 20,
            ms(t[t.len() / 2]),
            ms(t[0])
        );
    }
}

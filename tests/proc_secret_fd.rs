//! `secret:` and `secret_fd:` on `proc.exec` and `proc.start`: the new
//! program gets the given Bytes on one descriptor from 3 to 9, the read
//! end of a pipe that holds them whole, then end of file, and no other
//! descriptor above 2 (docs/reference.md, "Processes"). Asked for by
//! a secrets tool (Nov 18 2026): secret-run must `exec
//! /bin/sh run.sh` with a key on descriptor 9 for the Mac's OpenRouter
//! route, and no LightScript program could hand a child a descriptor above
//! 2. More descriptors for `proc.start` is the general case; this
//! is the secret's alone.
//!
//! Each new program's shell probes descriptors 3 to 63 itself, with the
//! test builtin's `[ -e /dev/fd/N ]` (`probe`), which opens nothing, so
//! the listing is the same on Linux and macOS and holds no descriptor of
//! a lister's own.
//!
//! 1. `proc.exec` with `secret_fd: 9`, and an inherited file open on
//!    descriptor 5 (not close-on-exec): the shell's `cat <&9` reads
//!    exactly the bytes, then end of file (it ends, so no write end stayed
//!    open), and 9 is the only descriptor above 2 it holds: 5 and the
//!    runtime's own, the pipe's read end above 9 included, are closed.
//! 2. `secret_fd: 5` over that inherited descriptor 5: the exec refuses,
//!    an `InvalidError` that says the program holds it, and closes and
//!    replaces nothing: descriptor 5 is still the inherited file
//!    (`proc.files`). An exec onto 6 then works.
//! 3. `secret_fd: 3`, the lowest: 3 alone. And after the program has
//!    named `stdio.output`, written on it and awaited a sleep, so the
//!    runtime's own descriptors (the readiness set, the wake pipe, the
//!    saved copies of 0 to 2, /dev/null) are open: an exec onto 3 and
//!    one onto 9 each work, as those sit at 10 or above.
//! 4. 4096 bytes, the most, arrive whole; 4097 are refused before any
//!    exec or start, as is a descriptor outside 3..9 computed at run time,
//!    each of kind `invalid`, and no message holds the bytes.
//! 5. A failed exec with a secret leaves the program able to exec again,
//!    with a secret, which arrives.
//! 6. `proc.start` with `secret_fd: 9`, alone and beside `nice: 19,
//!    group: true`: the child reads the bytes, then end of file, and holds
//!    no other descriptor above 2.
//! 7. The checker: `secret:` without `secret_fd:` and the reverse, a
//!    literal descriptor outside 3..9, a String secret, each with its help;
//!    a misnamed `pass_fds:` says to write `secret:`; node refuses
//!    `proc.start` with `secret:` by name.
//! 8. A start of a missing program with each `secret_fd:` from 3 to 9 is
//!    `NotFoundError`, not a start: on macOS the child's report pipe,
//!    which pipe(2) puts at the lowest free numbers, moves when its write
//!    end is where the secret goes.
//! 9. Linux: `confine:` beside `secret:` and `terminal: true` (no pipes,
//!    so the paths the start opens for its Landlock rules take the low
//!    numbers), with each `secret_fd:` from 3 to 9: the confined child
//!    still gets the bytes there, and nothing else above 2.
//! 10. Children that another task starts while `proc.exec` places its
//!     secret never hold the secret's descriptor (a start's clone or fork
//!     waits for the exec's last steps). tests/proc_exec_fork.rs forces
//!     that instant.
//! 11. macOS arm64 builds the exec, start, missing-program, after-I/O and
//!     low-descriptor-limit no-secret programs
//!     (cross-built; they ran on a Mac CI host for the PR).

#![cfg(unix)]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::raw::c_int;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused, so no test removes
/// anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_secret_fd")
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

/// `source` as `dir/<name>`, a dev build (`print` works only there), for
/// `target` when one is given.
fn build(dir: &Path, name: &str, source: &str, target: Option<&str>) -> PathBuf {
    let file = format!("{name}.lsc");
    std::fs::write(dir.join(&file), source).unwrap();
    let mut args = vec!["build", "--dev"];
    if let Some(target) = target {
        args.extend(["--target", target]);
    }
    args.extend([file.as_str(), "-o", name]);
    let out = lsc(dir, &args);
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

unsafe extern "C" {
    #[link_name = "dup2"]
    fn libc_dup2(from: c_int, to: c_int) -> c_int;
}

/// Runs `exe` with `args` in `dir`, with the file `extra` open on
/// descriptor 5 (not close-on-exec) when one is given; fails after 30
/// seconds, which a pipe whose write end stayed open would take.
fn run(dir: &Path, exe: &Path, args: &[&str], extra: Option<&Path>) -> Output {
    let mut command = Command::new(exe);
    command.args(args).current_dir(dir);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.process_group(0);
    let held = extra.map(|path| std::fs::File::open(path).unwrap());
    let raw = held.as_ref().map(std::os::fd::AsRawFd::as_raw_fd);
    unsafe {
        command.pre_exec(move || {
            if let Some(fd) = raw
                && libc_dup2(fd, 5) < 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = command.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(format!("-{pid}")).status();
            panic!("took longer than 30 seconds: a pipe's write end stayed open, or a read never ended");
        }
    }
}

/// The secret most tests give: text, a tab, newlines and a byte above 127.
const SECRET: &str = "key=synthetic-fixture-0123456789abcdef\n\tsecond line \u{e9}\n";

/// The shell's own probe of its descriptors 3 to 63: each that
/// `[ -e /dev/fd/N ]` finds is open, and its number goes into fds.out.
/// The test builtin opens nothing, where a probe by redirection would
/// see the shell's own saved copies: bash, macOS's /bin/sh, keeps a
/// builtin's stdin at 10 while `: <&N` runs, so `: <&10` finds it.
/// For the same reason each `echo` appends by itself, not the loop as
/// one redirected command. The loop's last probe finds nothing, so the
/// script ends with `true`: the shell's status is 0, and secret.out and
/// fds.out tell what it saw.
fn probe() -> String {
    let fds: Vec<String> = (3..64).map(|fd| fd.to_string()).collect();
    format!(
        ": > fds.out && for f in {}; do [ -e /dev/fd/$f ] && echo $f >> fds.out; done; true",
        fds.join(" ")
    )
}

/// The shell script the new program runs: the secret from descriptor
/// `FD` into secret.out (`cat` ends only at end of file), then the
/// probe's descriptors into fds.out.
fn script(fd: i64) -> String {
    format!("cat <&{fd} > secret.out && {}", probe())
}

/// `proc.exec` of the script with `secret:` and `secret_fd:`. The
/// descriptor is `FD` plus the count of the program's arguments, so a
/// test can make it one that only the runtime refuses.
const EXEC: &str = r#"
fn main[proc, stdio, args, log]():
  fd = FD + args.list().length()
  secret = SECRET_EXPR
  failed <= proc.exec("/bin/sh", args: ["-c", "SCRIPT"], secret: secret, secret_fd: fd)
  kind = if failed is InvalidError: "invalid" else: "other"
  print(f'exec failed: ${kind}: ${failed.message}')
"#;

/// `proc.start` of the script, then its wait; the descriptor as `EXEC`'s.
const START: &str = r#"
fn main[proc, stdio, args, log]():
  fd = FD + args.list().length()
  secret = SECRET_EXPR
  p <= proc.start("/bin/sh", args: ["-c", "SCRIPT"], secret: secret, secret_fd: fd EXTRA)
  if p is Process:
    _ <= p.wait()
    print("waited")
  elif p is IoError:
    kind = if p is InvalidError: "invalid" else: "other"
    print(f'start failed: ${kind}: ${p.message}')
"#;

/// A program of `template` for descriptor `fd`, the secret `expr` (a
/// LightScript expression), and `extra` labels for `proc.start`.
fn program(template: &str, fd: i64, expr: &str, extra: &str) -> String {
    let script = script(fd);
    template
        .replace("SCRIPT", &script)
        .replace("SECRET_EXPR", expr)
        .replace("EXTRA", extra)
        .replace("FD", &fd.to_string())
}

/// `SECRET` as a LightScript Bytes expression.
fn secret_expr() -> String {
    format!("{:?}.bytes()", SECRET).replace("\\u{e9}", "\u{e9}")
}

/// The descriptors above 2 the probe found, sorted.
fn listed(dir: &Path) -> Vec<u32> {
    let fds = std::fs::read_to_string(dir.join("fds.out")).unwrap();
    let mut fds: Vec<u32> = fds.split_whitespace().map(|fd| fd.parse().unwrap()).collect();
    fds.sort();
    fds
}

/// What the new program read on its descriptor.
fn read_secret(dir: &Path) -> Vec<u8> {
    std::fs::read(dir.join("secret.out")).unwrap()
}

/// 1: exec onto 9 with an inherited 5: exactly the bytes, end of file,
/// and 9 alone above 2.
#[test]
fn exec_gives_the_bytes_on_fd_9_and_closes_every_other() {
    let dir = fresh("exec9");
    let exe = build(&dir, "main", &program(EXEC, 9, &secret_expr(), ""), None);
    let extra = dir.join("extra.txt");
    std::fs::write(&extra, "inherited").unwrap();
    let out = run(&dir, &exe, &[], Some(&extra));
    assert!(out.status.success(), "{:?}\n{}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert!(!text(&out.stdout).contains("exec failed"), "{}", text(&out.stdout));
    assert_eq!(read_secret(&dir), SECRET.as_bytes());
    assert_eq!(listed(&dir), vec![9], "only the secret's descriptor above 2");
}

/// 2: exec onto 5, which the program inherited open: refused, of kind
/// `invalid`, without the bytes; 5 is still the inherited file, as
/// `proc.files` reads it; and an exec onto 6 then works.
#[test]
fn exec_onto_an_open_descriptor_is_refused_and_leaves_it() {
    let dir = fresh("exec5");
    let source = format!(
        r#"
fn main[proc, stdio, log]():
  failed <= proc.exec("/bin/sh", args: ["-c", "{five}"], secret: ("TOP" + "SECRET").bytes(), secret_fd: 5)
  kind = if failed is InvalidError: "invalid" else: "other"
  print(f'first: ${{kind}}: ${{failed.message}}')
  files <= proc.files(proc.selfPid())
  if files is IoError:
    print(f'files: ${{files.message}}')
    return
  for f in files:
    if f.fd == 5: print(f'five: ${{f.kind}} ${{f.path ?: "null"}}')
  again <= proc.exec("/bin/sh", args: ["-c", "{six}"], secret: {expr}, secret_fd: 6)
  print(f'second failed: ${{again.message}}')
"#,
        five = script(5),
        six = script(6),
        expr = secret_expr()
    );
    let exe = build(&dir, "main", &source, None);
    let extra = dir.join("extra.txt");
    std::fs::write(&extra, "inherited").unwrap();
    let out = run(&dir, &exe, &[], Some(&extra));
    let stdout = text(&out.stdout);
    let all = format!("{stdout}{}", text(&out.stderr));
    assert!(out.status.success(), "{:?}\n{all}", out.status);
    assert!(stdout.contains("first: invalid: proc.exec \"/bin/sh\": secret_fd: this program holds that descriptor open already"), "{all}");
    assert!(!all.contains("TOPSECRET"), "the bytes showed: {all}");
    let five = stdout
        .lines()
        .find(|line| line.starts_with("five: "))
        .unwrap_or_else(|| panic!("no descriptor 5: {all}"));
    assert!(five.starts_with("five: path "), "{five}");
    if cfg!(target_os = "linux") {
        assert!(five.ends_with("extra.txt"), "descriptor 5 is not the inherited file: {five}");
    }
    assert!(!stdout.contains("second failed"), "{all}");
    assert_eq!(read_secret(&dir), SECRET.as_bytes());
    assert_eq!(listed(&dir), vec![6]);
}

/// 3: the lowest descriptor, 3, alone above 2.
#[test]
fn exec_onto_3_gives_3_alone() {
    let dir = fresh("exec3");
    let exe = build(&dir, "main", &program(EXEC, 3, &secret_expr(), ""), None);
    let out = run(&dir, &exe, &[], None);
    assert!(out.status.success(), "{:?}\n{}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(read_secret(&dir), SECRET.as_bytes());
    assert_eq!(listed(&dir), vec![3]);
}

/// 3: once the runtime's own descriptors are open (`stdio.output`
/// named and written on, a sleep awaited), an exec onto 3 and one onto 9
/// each find the number free and work.
const AFTER_IO: &str = r#"
fn main[proc, stdio, clock, args, log]():
  w = stdio.output.writer()
  _ <= w.writeLine("ready")
  _ <= w.flush()
  await clock.sleepMs(1)
  fd = FD + args.list().length()
  failed <= proc.exec("/bin/sh", args: ["-c", "SCRIPT"], secret: SECRET_EXPR, secret_fd: fd)
  print(f'exec failed: ${failed.message}')
"#;

/// 3: after the program's own I/O, 3 and 9 are free for the secret.
#[test]
fn exec_after_the_runtime_opened_its_own_descriptors_onto_3_and_9() {
    for fd in [3, 9] {
        let dir = fresh(&format!("after-io-{fd}"));
        let exe = build(&dir, "main", &program(AFTER_IO, fd, &secret_expr(), ""), None);
        let out = run(&dir, &exe, &[], None);
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{fd}: {:?}\n{stdout}{}", out.status, text(&out.stderr));
        assert!(!stdout.contains("exec failed"), "{fd}: {stdout}");
        assert!(stdout.starts_with("ready\n"), "{fd}: stdout={stdout:?}, stderr={:?}", text(&out.stderr));
        assert_eq!(read_secret(&dir), SECRET.as_bytes(), "{fd}");
        assert_eq!(listed(&dir), vec![fd as u32], "{fd}");
    }
}

/// 4: 4096 bytes arrive whole, by exec and by start.
#[test]
fn the_most_bytes_arrive_whole() {
    let most = "\"s\".repeat(4095).bytes() + \"!\".bytes()";
    let mut expected = vec![b's'; 4095];
    expected.push(b'!');
    for (name, template) in [("exec", EXEC), ("start", START)] {
        let dir = fresh(&format!("most-{name}"));
        let exe = build(&dir, "main", &program(template, 9, most, ""), None);
        let out = run(&dir, &exe, &[], None);
        assert!(out.status.success(), "{name}: {:?}\n{}{}", out.status, text(&out.stdout), text(&out.stderr));
        assert!(!text(&out.stdout).contains("failed"), "{name}: {}", text(&out.stdout));
        assert_eq!(read_secret(&dir), expected, "{name}");
        assert_eq!(listed(&dir), vec![9], "{name}");
    }
}

/// 4: 4097 bytes, or a descriptor that is 10 or 2 only at run time, are
/// refused by exec and start alike, an `InvalidError`, and run nothing;
/// no message holds the bytes.
#[test]
fn too_many_bytes_or_a_descriptor_out_of_range_is_refused_without_the_bytes() {
    let big = "\"TOPSECRET\".repeat(455).bytes() + \"XY\".bytes()";
    // 9 * 455 + 2 = 4097.
    let cases: [(&str, i64, &str, &[&str], &str); 3] = [
        ("size", 9, big, &[], "secret: more than 4096 bytes"),
        ("high", 9, "\"TOPSECRET\".bytes()", &["x"], "secret_fd: the descriptor must be 3 to 9"),
        ("low", 2, "\"TOPSECRET\".bytes()", &[], "secret_fd: the descriptor must be 3 to 9"),
    ];
    for (template_name, template) in [("exec", EXEC), ("start", START)] {
        for (name, fd, expr, args, said) in cases {
            let dir = fresh(&format!("refused-{template_name}-{name}"));
            let exe = build(&dir, "main", &program(template, fd, expr, ""), None);
            let out = run(&dir, &exe, args, None);
            let stdout = text(&out.stdout);
            let all = format!("{stdout}{}", text(&out.stderr));
            assert!(out.status.success(), "{template_name} {name}: {:?}\n{all}", out.status);
            assert!(
                stdout.contains(&format!("{template_name} failed: invalid: ")),
                "{template_name} {name}: {all}"
            );
            assert!(stdout.contains(said), "{template_name} {name}: {all}");
            assert!(!all.contains("TOPSECRET"), "{template_name} {name}: the bytes showed: {all}");
            assert!(!dir.join("secret.out").exists(), "{template_name} {name}: a program ran");
        }
    }
}

/// 5: a failed exec with a secret, then one that works: the first left
/// nothing in the way of the second, whose secret arrives.
#[test]
fn a_failed_exec_with_a_secret_leaves_the_program_able_to_exec_again() {
    let dir = fresh("again");
    let script = script(6);
    let source = format!(
        r#"
fn main[proc, stdio, log]():
  failed <= proc.exec("/nonexistent/program", args: [], secret: ("TOP" + "SECRET").bytes(), secret_fd: 5)
  print(f'first: ${{failed.message}}')
  again <= proc.exec("/bin/sh", args: ["-c", "{script}"], secret: {expr}, secret_fd: 6)
  print(f'second failed: ${{again.message}}')
"#,
        expr = secret_expr()
    );
    let exe = build(&dir, "main", &source, None);
    let extra = dir.join("extra.txt");
    std::fs::write(&extra, "inherited").unwrap();
    let out = run(&dir, &exe, &[], Some(&extra));
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}{}", out.status, text(&out.stderr));
    assert!(stdout.contains("first: proc.exec \"/nonexistent/program\""), "{stdout}");
    assert!(!stdout.contains("TOPSECRET"), "{stdout}");
    assert!(!stdout.contains("second failed"), "{stdout}");
    assert_eq!(read_secret(&dir), SECRET.as_bytes());
    assert_eq!(listed(&dir), vec![6]);
}

/// 6: start onto 9, alone, then beside `nice: 19, group: true`: the
/// bytes, end of file, and no other descriptor above 2.
#[test]
fn start_gives_the_bytes_on_fd_9_and_closes_every_other() {
    for (name, extra) in [("alone", ""), ("beside", ", nice: 19, group: true")] {
        let dir = fresh(&format!("start-{name}"));
        let exe = build(&dir, "main", &program(START, 9, &secret_expr(), extra), None);
        let inherited = dir.join("extra.txt");
        std::fs::write(&inherited, "inherited").unwrap();
        let out = run(&dir, &exe, &[], Some(&inherited));
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{name}: {:?}\n{stdout}{}", out.status, text(&out.stderr));
        assert!(stdout.contains("waited"), "{name}: {stdout}{}", text(&out.stderr));
        assert_eq!(read_secret(&dir), SECRET.as_bytes(), "{name}");
        assert_eq!(listed(&dir), vec![9], "{name}");
    }
}

/// 7: the checker's refusals, each with what to write.
#[test]
fn the_checker_pairs_the_labels_bounds_the_descriptor_and_node_refuses_it() {
    let dir = fresh("checker");
    let start = |labels: &str| {
        format!(
            "fn main[proc]():\n  p <= proc.start(\"/bin/true\", args: []{labels})\n  if p is Process: _ <= p.wait()\n"
        )
    };
    let exec = |labels: &str| {
        format!(
            "fn main[proc, stdio, log]():\n  failed <= proc.exec(\"/bin/true\", args: []{labels})\n  _ <= log.out(failed.message)\n"
        )
    };
    let refusals: [(&str, &str); 7] = [
        (", secret: \"k\".bytes()", "`secret:` needs `secret_fd:`"),
        (", secret_fd: 9", "`secret_fd:` needs `secret:`"),
        (", secret: \"k\".bytes(), secret_fd: 2", "`secret_fd:` must be 3 to 9"),
        (", secret: \"k\".bytes(), secret_fd: 10", "`secret_fd:` must be 3 to 9"),
        (", secret: \"k\".bytes(), secret_fd: -1", "`secret_fd:` must be 3 to 9"),
        (", secret: \"k\", secret_fd: 9", "`secret:` takes Bytes"),
        (", secret: \"k\".bytes(), secret_fd: \"9\"", "`secret_fd:` takes an int"),
    ];
    for (labels, said) in refusals {
        for (call, source) in [("start", start(labels)), ("exec", exec(labels))] {
            let out = checked(&dir, &source, &[]);
            let stderr = text(&out.stderr);
            assert!(!out.status.success(), "{call}{labels} checked");
            assert!(stderr.contains(said), "{call}{labels}: {stderr}");
        }
    }
    for (call, source) in [
        ("start", start(", secret: \"k\".bytes(), secret_fd: 9")),
        ("exec", exec(", secret: \"k\".bytes(), secret_fd: 9")),
    ] {
        let out = checked(&dir, &source, &[]);
        assert!(out.status.success(), "{call}: {}", text(&out.stderr));
    }
    let misnamed = checked(&dir, &start(", pass_fds: [9]"), &[]);
    assert!(
        text(&misnamed.stderr).contains("write `secret: key, secret_fd: 9`"),
        "{}",
        text(&misnamed.stderr)
    );
    let node = checked(&dir, &start(", secret: \"k\".bytes(), secret_fd: 9"), &["--target", "node"]);
    assert!(!node.status.success(), "node took secret:");
    assert!(
        text(&node.stderr).contains("`secret:` is native only: the node target does not implement it"),
        "{}",
        text(&node.stderr)
    );
    let plain = checked(&dir, &start(""), &["--target", "node"]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
}

/// 8: a terminal-sharing start of a missing program, with each descriptor
/// from 3 to 9. Without terminal sharing, the standard-stream pipes can
/// occupy the low numbers and leave the report writer above 9, missing
/// the collision this test must catch. Here the runtime's descriptors
/// and secret reader move above 9, leaving low numbers for the report pipe.
const MISSING: &str = r#"
fn main[proc, stdio]():
  for fd in [3, 4, 5, 6, 7, 8, 9]:
    p <= proc.start("/nonexistent/program", args: [], secret: ("TOP" + "SECRET").bytes(), secret_fd: fd, terminal: true)
    if p is Process:
      _ <= p.wait()
      print(f'${fd} started')
    elif p is NotFoundError:
      print(f'${fd} not found')
    elif p is IoError:
      print(f'${fd} other: ${p.message}')
"#;

/// 8: each start of the missing program is `NotFoundError`, and none
/// shows the bytes.
#[test]
fn a_missing_program_is_not_found_with_each_descriptor() {
    let dir = fresh("missing");
    let exe = build(&dir, "main", MISSING, None);
    let out = run(&dir, &exe, &[], None);
    let stdout = text(&out.stdout);
    let all = format!("{stdout}{}", text(&out.stderr));
    assert!(out.status.success(), "{:?}\n{all}", out.status);
    let expected: Vec<String> = (3..10).map(|fd| format!("{fd} not found")).collect();
    assert_eq!(stdout.lines().collect::<Vec<_>>(), expected, "{all}");
    assert!(!all.contains("TOPSECRET"), "{all}");
}

/// 9: `confine:` (with `fs` and `proc`, best effort, so a kernel without
/// Landlock still runs it; with `fs.write`, the rules keep lsc's own
/// folder out, so the start opens paths for them) beside `secret:` and
/// `terminal: true`, with each descriptor from 3 to 9: the confined child
/// still gets the bytes there, and nothing else above 2. Without
/// `terminal:` the start's pipes would take the low numbers first; with
/// it, the rules' paths do, and a secret placed before Landlock read them
/// would replace one.
#[cfg(target_os = "linux")]
#[test]
fn a_confined_start_keeps_the_secret() {
    for fd in 3..10 {
        let dir = fresh(&format!("confined-{fd}"));
        let source = format!(
            r#"
fn main[proc, stdio]():
  grants = proc.grantsOf(["fs", "proc"], best_effort: true)
  if grants is IoError:
    print("grants failed: " + grants.message)
    return
  p <= proc.start("/bin/sh", args: ["-c", "{script}"], secret: {expr}, secret_fd: {fd}, terminal: true, confine: grants)
  if p is Process:
    _ <= p.wait()
    print("waited")
  elif p is IoError:
    print(f'start failed: ${{p.message}}')
"#,
            script = script(fd),
            expr = secret_expr()
        );
        let exe = build(&dir, "main", &source, None);
        let out = run(&dir, &exe, &[], None);
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{fd}: {:?}\n{stdout}{}", out.status, text(&out.stderr));
        assert!(stdout.contains("waited"), "{fd}: {stdout}{}", text(&out.stderr));
        assert_eq!(read_secret(&dir), SECRET.as_bytes(), "{fd}");
        assert_eq!(listed(&dir), vec![fd as u32], "{fd}");
    }
}

/// 10: a task starts children, each probing its own descriptors into a
/// file of its own, while `main` execs with `secret_fd: 9`. A start's
/// own pipe or pidfd may sit on 9 at that moment, and the exec refuses
/// it as in use (an `InvalidError`): `main` tries again, as a busy
/// program would.
const RACE: &str = r#"
fn starter[proc]():
  let i = 0
  while i < 400:
    p <= proc.start("/bin/sh", args: ["-c", "PROBE"])
    if p is Process: _ <= p.wait()
    now i = i.add(1, saturate)

fn main[proc, clock, stdio, task]():
  h = task starter()
  await clock.sleepMs(30)
  let refused = 0
  while refused < 200:
    failed <= proc.exec("/bin/sh", args: ["-c", "SCRIPT"], secret: SECRET_EXPR, secret_fd: 9)
    if failed is InvalidError:
      now refused = refused.add(1, saturate)
      await clock.sleepMs(1)
    else:
      print(f'exec failed: ${failed.message}')
      break
  print(f'exec refused ${refused} times')
  await h
"#;

/// 10: each completed child probe of the starter finds no open
/// descriptor from 9 through 16.
/// The window is short, so the program runs four times, each in a
/// folder of its own.
#[test]
fn children_started_during_an_exec_never_hold_the_secret() {
    let built = fresh("race");
    let child = "f=c.$$; for g in 9 10 11 12 13 14 15 16; do [ -e /dev/fd/$g ] && echo $g >> $f.part; done; touch $f.part && mv $f.part $f.out";
    let source =
        RACE.replace("PROBE", child).replace("SCRIPT", &script(9)).replace("SECRET_EXPR", &secret_expr());
    let exe = build(&built, "main", &source, None);
    for round in 0..4 {
        let dir = fresh(&format!("race-{round}"));
        let out = run(&dir, &exe, &[], None);
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "round {round}: {:?}\n{stdout}{}", out.status, text(&out.stderr));
        assert!(!stdout.contains("exec failed"), "round {round}: {stdout}");
        assert!(
            dir.join("secret.out").exists(),
            "round {round}: the script read no descriptor 9:\n{stdout}{}",
            text(&out.stderr)
        );
        assert_eq!(read_secret(&dir), SECRET.as_bytes(), "round {round}");
        assert_eq!(listed(&dir), vec![9], "round {round}");
        // A child the starter started just before the exec may still be
        // probing: give it a moment, then read every finished probe.
        std::thread::sleep(Duration::from_secs(2));
        let mut probes = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name.starts_with("c.") && name.ends_with(".out") {
                probes += 1;
                let held = std::fs::read_to_string(&path).unwrap();
                assert_eq!(held, "", "round {round}: {name} held a descriptor from 9 to 16: {held}");
            }
        }
        assert!(probes > 0, "round {round}: no child of the starter ran before the exec");
    }
}

/// A no-secret terminal start must not need a descriptor numbered 10 or
/// above just to report a failed exec. The Mac runner also executes this
/// cross-built fixture with `ulimit -n 10`.
const LOW_LIMIT: &str = r#"
fn main[proc, stdio]():
  p <= proc.start("/bin/sh", args: ["-c", "echo plain-started"], terminal: true)
  if p is Process:
    _ <= p.wait()
  elif p is IoError:
    print("plain failed: " + p.message)
"#;

#[cfg(target_os = "macos")]
#[test]
fn a_plain_terminal_start_works_below_descriptor_10() {
    let dir = fresh("lowlimit");
    let exe = build(&dir, "main", LOW_LIMIT, None);
    let out = run(
        &dir,
        Path::new("/bin/sh"),
        &["-c", "ulimit -n 10; exec \"$1\"", "lowlimit", exe.to_str().unwrap()],
        None,
    );
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), "plain-started\n", "{}", text(&out.stderr));
}

/// 11: the exec, start, missing-program, after-I/O and low-limit programs
/// build for macOS arm64.
#[test]
fn the_programs_build_for_macos() {
    let dir = fresh("macos");
    build(&dir, "exec", &program(EXEC, 9, &secret_expr(), ""), Some("arm64-macos"));
    build(&dir, "start", &program(START, 9, &secret_expr(), ""), Some("arm64-macos"));
    build(&dir, "missing", MISSING, Some("arm64-macos"));
    build(&dir, "lowlimit", LOW_LIMIT, Some("arm64-macos"));
    build(&dir, "afterio3", &program(AFTER_IO, 3, &secret_expr(), ""), Some("arm64-macos"));
    build(&dir, "afterio9", &program(AFTER_IO, 9, &secret_expr(), ""), Some("arm64-macos"));
}

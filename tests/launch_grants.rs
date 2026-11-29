//! `--grant`: whoever builds or runs a program grants its `main` less than it
//! lists, and the language's own checks of a narrowing hold the program to
//! it, as if a caller had passed `main[fs.read.under(dir), ...]()`. Each
//! test builds real programs with the lsc under test: the errors of a grant
//! that is missing, wider than `main`'s capability, of one `main` does not
//! list, given twice or malformed; the refusals of a target or a library
//! that takes none; and, at run time, `fs.read.under`, `net.only`
//! and `proc.only` grants that refuse what they leave out, through a call,
//! a task, a closure, a task in a task and a narrower list, from `lsc run`
//! and from a binary `lsc build` made, and a `proc.only` grant that leaves
//! `proc.sandboxWarnings` as it is. A build with grants is never the run
//! cache's entry for one without, nor for other grants. One test reads
//! lsc2's sources instead: it parses the grants once, and hands them down.
//! tests/compiler_lsc2_front.rs runs grants through the front door's child.
#![cfg(unix)]

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A new folder for case `name`, with `files`, and its own run cache.
fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("launch_grants").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// What `lsc <args>` prints on stdout; the test fails if it fails.
fn ran(dir: &Path, args: &[&str]) -> String {
    let out = lsc(dir, args);
    assert!(out.status.success(), "lsc {args:?}:\n{}", text(&out.stderr));
    text(&out.stdout)
}

/// `lsc <args>` fails and says `want` on stderr. The match is `contains`:
/// an error line starts with its place, `files.lsc:<line>:<col>: error:`,
/// and the `lsc doc` line can follow it.
fn refused(dir: &Path, args: &[&str], want: &str) {
    let out = lsc(dir, args);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "lsc {args:?} passed:\n{}{stderr}", text(&out.stdout));
    assert!(stderr.contains(want), "lsc {args:?}:\n{stderr}\nwanted: {want}");
}

/// `args` with each grant before it as `--grant <grant>`.
fn granted(command: &str, grants: &[&str], rest: &[&str]) -> Vec<String> {
    let mut words = vec![command.to_string()];
    for grant in grants {
        words.push("--grant".to_string());
        words.push(grant.to_string());
    }
    words.extend(rest.iter().map(|word| word.to_string()));
    words
}

fn words(all: &[String]) -> Vec<&str> {
    all.iter().map(String::as_str).collect()
}

/// Reads under its first argument, a folder that holds `in/a.txt`,
/// `in/deeper/c.txt` and `b.txt`, through each way a capability travels.
const FILES: &str = "fn later[fs.read](path: str) -> str:
  r <= fs.readTextStrict(path)
  if r is IoError:
    if r is SandboxError: return \"refused\"
    return \"failed: \" + r.message
  \"read \" + r

fn relay[fs.read, task](path: str) -> str:
  await (task later(path))

fn main[fs.read, task, log, args]():
  root = args.list().get(0) ?: \"\"
  jail = root + \"/in\"
  a <= later(jail + \"/a.txt\")
  _ <= log.out(\"call: \" + a)
  b <= later(root + \"/b.txt\")
  _ <= log.out(\"call: \" + b)
  up <= later(jail + \"/../b.txt\")
  _ <= log.out(\"dot-dot: \" + up)
  t = task later(jail + \"/a.txt\")
  u = task later(root + \"/b.txt\")
  _ <= log.out(\"task: \" + t.await)
  _ <= log.out(\"task: \" + u.await)
  f = p => later(p).await
  _ <= log.out(\"closure: \" + f(jail + \"/a.txt\"))
  _ <= log.out(\"closure: \" + f(root + \"/b.txt\"))
  r = task relay(jail + \"/a.txt\")
  s = task relay(root + \"/b.txt\")
  _ <= log.out(\"task in a task: \" + r.await)
  _ <= log.out(\"task in a task: \" + s.await)
  n = task later[fs.read.under(jail + \"/deeper\")](jail + \"/a.txt\")
  m = task later[fs.read.under(jail + \"/deeper\")](jail + \"/deeper/c.txt\")
  _ <= log.out(\"narrower: \" + n.await)
  _ <= log.out(\"narrower: \" + m.await)
";

/// What `FILES` prints with `main`'s `fs.read` whole.
const WHOLE: &str = "call: read a
call: read b
dot-dot: read b
task: read a
task: read b
closure: read a
closure: read b
task in a task: read a
task in a task: read b
narrower: refused
narrower: read c
";

/// What `FILES` prints under `fs.read.under=<root>/in`.
const UNDER_IN: &str = "call: read a
call: refused
dot-dot: refused
task: read a
task: refused
closure: read a
closure: refused
task in a task: read a
task in a task: refused
narrower: refused
narrower: read c
";

/// What `FILES` prints under `fs.read.under=<root>/in/deeper`.
const UNDER_DEEPER: &str = "call: refused
call: refused
dot-dot: refused
task: refused
task: refused
closure: refused
closure: refused
task in a task: refused
task in a task: refused
narrower: refused
narrower: read c
";

/// `FILES` in a new workspace with the files it reads; the workspace and
/// its root, as the program takes it.
fn files_case(name: &str) -> (PathBuf, String) {
    let dir = workspace(
        name,
        &[("files.lsc", FILES), ("root/in/a.txt", "a"), ("root/in/deeper/c.txt", "c"), ("root/b.txt", "b")],
    );
    let root = dir.join("root").to_str().unwrap().to_string();
    (dir, root)
}

#[test]
fn a_grant_that_main_cannot_take_is_an_error() {
    let writer = "fn main[fs, log]() -> null | IoError:
  await fs.writeText(\"x.txt\", \"x\")!
  r <= fs.readTextStrict(\"x.txt\")
  _ <= log.out(r!)
  null
";
    let dir = workspace("errors", &[("files.lsc", FILES), ("writer.lsc", writer)]);
    let cases: [(&[&str], &str); 7] = [
        (
            &["fs.read.under=./in"],
            "`main` lists `task`, `log` and `args`, which no `--grant` grants: with grants, `main` gets only what they give",
        ),
        (
            &["fs.under=./in", "task", "log", "args"],
            "`--grant fs.under=./in` is wider than `main`'s `fs.read`: a grant can only narrow what `main` lists",
        ),
        (
            &["fs.read", "task", "log", "args", "net"],
            "`--grant net` grants `net`, which `main` does not list",
        ),
        (
            &["fs.read", "task", "log", "log", "args"],
            "`--grant` grants `log` twice, as `log` and `log`: give each capability one grant",
        ),
        (&["fs.read", "net.only=example.com"], "`net.only` takes a host and a port from 1 to 65535"),
        (&["fs.raed"], "`fs.raed` is no capability (did you mean `fs.read`?)"),
        (&["log=x"], "`log` takes no value: grant it whole, as `--grant log`"),
    ];
    for (command, rest) in [("check", &["files.lsc"][..]), ("run", &["files.lsc", "--", "."][..])] {
        for (grants, want) in cases {
            refused(&dir, &words(&granted(command, grants, rest)), want);
        }
    }
    refused(
        &dir,
        &words(&granted("build", &["fs.read.under=.", "log"], &["writer.lsc"])),
        "`--grant fs.read.under=.` narrows `main`'s `fs` to `fs.read`, which a grant cannot do yet: `main`'s code is checked with `fs`",
    );
    // A grant with nothing after it names no capability.
    refused(&dir, &["check", "files.lsc", "--grant"], "`--grant` needs a capability");
    // Each grant the program needs, as the error's help says: it checks.
    ran(&dir, &words(&granted("check", &["fs.read.under=./in", "task", "log", "args"], &["files.lsc"])));
}

#[test]
fn a_grant_goes_with_a_native_program_only() {
    let dir = workspace("commands", &[("files.lsc", FILES)]);
    // `lsc ir` went with the Rust lsc (docs/upgrading/next/the-rust-lsc-is-gone.md),
    // so this file holds no case of it. lsc2's refusal for another command
    // is in compiler/lsc2/launch_grants.test.lsc.
    refused(
        &dir,
        &["build", "--target", "node", "--grant", "log", "files.lsc"],
        "`--grant` holds a native program so far: drop `--target node`",
    );
    // The bare-metal target, which `main` never starts on (it starts at
    // `osMain`), refuses the flag in the target's own name, before any
    // source is read; `check` refuses the target itself, grants or not.
    refused(
        &dir,
        &["build", "--target", "aarch64-none", "--grant", "log", "files.lsc", "-o", "bare"],
        "`--grant` holds a native program so far: drop `--target aarch64-none`",
    );
    assert!(!dir.join("bare").exists(), "a refused bare-metal build wrote its image");
    refused(
        &dir,
        &["check", "--target", "aarch64-none", "--grant", "log", "files.lsc"],
        "`--target aarch64-none` works only with `build`, not `check`",
    );
    // lsc2's own build form takes the bare target, as `arm64-none`, and with it
    // a grant: the typer refuses the grant on the bare program it makes
    // (launch_grants.lsc, `launchGrantsBareRefusal`), which starts at `osMain`
    // and has no `main` to narrow, so the grant is never dropped. It names the
    // target as this form's user typed it, `arm64-none`.
    std::fs::write(dir.join("os.lsc"), "pub fn osMain(deviceTree: int) -> int:\n  deviceTree\n").unwrap();
    refused(
        &dir,
        &["--grant", "log", "--target", "arm64-none", "os.lsc", "-o", "image"],
        "`--grant` holds a native program so far: drop `--target arm64-none`",
    );
    assert!(!dir.join("image").exists(), "a refused bare-metal build wrote its image");
    // The same for a bare program that imports a module, which that form
    // builds by its linked path (`buildLinked`), not `compile`.
    std::fs::create_dir_all(dir.join("util")).unwrap();
    std::fs::write(dir.join("util/util.lsc"), "pub fn same(n: int) -> int:\n  n\n").unwrap();
    std::fs::write(
        dir.join("os-linked.lsc"),
        "import util\n\npub fn osMain(deviceTree: int) -> int:\n  util.same(deviceTree)\n",
    )
    .unwrap();
    refused(
        &dir,
        &["--grant", "log", "--target", "arm64-none", "os-linked.lsc", "-o", "linked-image"],
        "`--grant` holds a native program so far: drop `--target arm64-none`",
    );
    assert!(!dir.join("linked-image").exists(), "a refused bare-metal build wrote its image");
    refused(&dir, &["check", "--lib", "--grant", "log", "files.lsc"], "`--lib` checks or builds no `main`");
}

#[test]
fn an_fs_grant_holds_each_way_a_capability_travels() {
    let (dir, root) = files_case("files");
    let all = ["task", "log", "args"].map(|grant| format!("--grant={grant}"));
    let run = |under: Option<String>| -> String {
        let mut args = vec!["run".to_string()];
        match under {
            Some(under) => args.extend(["--grant".to_string(), format!("fs.read.under={under}")]),
            None => args.push("--grant=fs.read".to_string()),
        }
        args.extend(all.iter().cloned());
        args.extend(["files.lsc".to_string(), "--".to_string(), root.clone()]);
        ran(&dir, &words(&args))
    };
    // No flag: `main` gets its `fs.read` whole, as before.
    assert_eq!(ran(&dir, &["run", "files.lsc", "--", &root]), WHOLE);
    assert_eq!(run(Some(format!("{root}/in"))), UNDER_IN);
    // Another path is another build, never the cache's entry for the first.
    assert_eq!(run(Some(format!("{root}/in/deeper"))), UNDER_DEEPER);
    // A whole grant is `main`'s capability whole.
    assert_eq!(run(None), WHOLE);
    // And the build without grants, from the warm cache, is unchanged.
    assert_eq!(ran(&dir, &["run", "files.lsc", "--", &root]), WHOLE);
    // A relative path is the folder's from where the program runs.
    let mut relative =
        granted("run", &["fs.read.under=root/in", "task", "log", "args"], &["files.lsc", "--"]);
    relative.push(root.clone());
    assert_eq!(ran(&dir, &words(&relative)), UNDER_IN);
}

/// Switch `lightscript/launch-grants`: `--unstable-grant`, the flag's old
/// name, is an error that names `--grant`, as two words or as
/// `--unstable-grant=<grant>`, on every command (AGENTS.md principle 4);
/// after `run`'s first source it is the program's own word.
#[test]
fn the_old_name_is_refused_naming_the_new_one() {
    let (dir, root) = files_case("old_name");
    // The same grants under `--grant` run `files.lsc` to success, so the old
    // name could only fail here by being refused: a warning alias would run it.
    assert_eq!(
        ran(
            &dir,
            &[
                "run",
                "--grant",
                "fs.read",
                "--grant",
                "task",
                "--grant",
                "log",
                "--grant",
                "args",
                "files.lsc",
                "--",
                &root
            ]
        ),
        WHOLE
    );
    let whole_grants = [
        "run",
        "--unstable-grant",
        "fs.read",
        "--unstable-grant",
        "task",
        "--unstable-grant",
        "log",
        "--unstable-grant",
        "args",
        "files.lsc",
        "--",
        &root,
    ];
    for words in [
        whole_grants.to_vec(),
        vec![
            "run",
            "--unstable-grant=fs.read",
            "--grant",
            "task",
            "--grant",
            "log",
            "--grant",
            "args",
            "files.lsc",
            "--",
            &root,
        ],
        vec!["run", "--unstable-grant", "log", "files.lsc"],
        vec!["run", "--unstable-grant=log", "files.lsc"],
        vec!["check", "--unstable-grant", "log", "files.lsc"],
        vec!["fmt", "--unstable-grant", "log", "files.lsc"],
    ] {
        let out = lsc(&dir, &words);
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "lsc {words:?} passed:\n{}{stderr}", text(&out.stdout));
        assert!(
            stderr.contains("`--unstable-grant` is now `--grant`: write `--grant`"),
            "lsc {words:?}:\n{stderr}"
        );
        // Refused, not warned and run: no warning, and the program wrote nothing.
        assert!(!stderr.contains("warning"), "lsc {words:?}:\n{stderr}");
        assert!(text(&out.stdout).is_empty(), "lsc {words:?} printed:\n{}", text(&out.stdout));
    }
    let words = workspace(
        "old_name_words",
        &[(
            "words.lsc",
            "fn main[args]() -> int in 0..255:\n  if (args.list().get(0) ?: \"\") == \"--unstable-grant\": return 0\n  1\n",
        )],
    );
    let passed = lsc(&words, &["run", "words.lsc", "--unstable-grant"]);
    assert!(passed.status.success(), "{}", text(&passed.stderr));
    assert!(!text(&passed.stderr).contains("warning"), "{}", text(&passed.stderr));
}

#[test]
fn a_scripts_line_carries_its_grants() {
    // As the kernel starts `./reader <root>` for a `#!/usr/bin/env -S lsc
    // run --grant ...` line: the grants, the script, then its
    // own arguments, a folder among them, which stay the program's.
    let (dir, root) = files_case("script");
    let script = dir.join("reader");
    std::fs::write(&script, format!("#!/usr/bin/env -S lsc run\n{FILES}")).unwrap();
    let mut args = granted("run", &["fs.read.under=root/in", "task", "log", "args"], &["./reader"]);
    args.push(root.clone());
    assert_eq!(ran(&dir, &words(&args)), UNDER_IN);
}

#[test]
fn a_built_program_keeps_its_grants() {
    let (dir, root) = files_case("built");
    let under = format!("fs.read.under={root}/in");
    let granted_out = dir.join("granted");
    let whole_out = dir.join("whole");
    let built = granted(
        "build",
        &[&under, "task", "log", "args"],
        &["files.lsc", "-o", granted_out.to_str().unwrap()],
    );
    ran(&dir, &words(&built));
    ran(&dir, &["build", "files.lsc", "-o", whole_out.to_str().unwrap()]);
    for (program, want) in [(&granted_out, UNDER_IN), (&whole_out, WHOLE)] {
        let out = Command::new(program).arg(&root).output().unwrap();
        assert!(out.status.success(), "{}: {}", program.display(), text(&out.stderr));
        assert_eq!(text(&out.stdout), want, "{}", program.display());
    }
}

/// `main` lists `fs.read` as optional: it reads under its first argument
/// where it holds it, through a call, a task and a closure, and says
/// `absent` where it does not.
const OPTIONAL: &str = "fn later[fs.read?](path: str) -> str:
  if fs.read is null: return \"absent\"
  r <= fs.readTextStrict(path)
  if r is IoError:
    if r is SandboxError: return \"refused\"
    return \"failed: \" + r.message
  \"read \" + r

fn main[fs.read?, task, log, args]():
  root = args.list().get(0) ?: \"\"
  if fs.read != null:
    _ <= log.out(\"main: present\")
  else:
    _ <= log.out(\"main: absent\")
  a <= later(root + \"/in/a.txt\")
  _ <= log.out(\"call: \" + a)
  b <= later(root + \"/b.txt\")
  _ <= log.out(\"call: \" + b)
  t = task later(root + \"/in/a.txt\")
  _ <= log.out(\"task: \" + t.await)
  f = p => later(p).await
  _ <= log.out(\"closure: \" + f(root + \"/b.txt\"))
";

/// What `OPTIONAL` prints with `fs.read` whole.
const OPTIONAL_PRESENT: &str = "main: present
call: read a
call: read b
task: read a
closure: read b
";

/// What `OPTIONAL` prints with `fs.read.under=<root>/in`.
const OPTIONAL_NARROWED: &str = "main: present
call: read a
call: refused
task: read a
closure: refused
";

/// What `OPTIONAL` prints with no grant of `fs.read`.
const OPTIONAL_ABSENT: &str = "main: absent
call: absent
call: absent
task: absent
closure: absent
";

/// With grants, an optional
/// capability of `main` that no grant gives is absent, and one a grant
/// gives is present, whole or narrowed; with none, it is present.
/// `--grant none` turns grants on with nothing granted, alone.
/// A required one no grant gives is still the error, whose help offers
/// `fs?`. Each through `lsc run` and a built program.
#[test]
fn an_optional_capability_no_grant_gives_is_absent() {
    let dir = workspace(
        "optional",
        &[
            ("optional.lsc", OPTIONAL),
            ("all.lsc", "fn main[fs?, log?]():\n  if fs is null and log is null: pass\n"),
            ("root/in/a.txt", "a"),
            ("root/b.txt", "b"),
        ],
    );
    let root = dir.join("root").to_str().unwrap().to_string();
    let run = |grants: &[&str]| -> String {
        let mut args = granted("run", grants, &["optional.lsc", "--"]);
        args.push(root.clone());
        ran(&dir, &words(&args))
    };
    // No grants: present, as before.
    assert_eq!(ran(&dir, &["run", "optional.lsc", "--", &root]), OPTIONAL_PRESENT);
    // Left out: absent, in `main` and everywhere it reaches.
    assert_eq!(run(&["task", "log", "args"]), OPTIONAL_ABSENT);
    // Granted whole, or narrowed: present, held to the narrowing.
    assert_eq!(run(&["fs.read", "task", "log", "args"]), OPTIONAL_PRESENT);
    let under = format!("fs.read.under={root}/in");
    assert_eq!(run(&[&under, "task", "log", "args"]), OPTIONAL_NARROWED);
    // The absent build is another cache entry, never the present one's.
    assert_eq!(run(&["task", "log", "args"]), OPTIONAL_ABSENT);
    assert_eq!(ran(&dir, &["run", "optional.lsc", "--", &root]), OPTIONAL_PRESENT);

    // A built program keeps the absence it was built with.
    let absent_out = dir.join("absent");
    let build =
        granted("build", &["task", "log", "args"], &["optional.lsc", "-o", absent_out.to_str().unwrap()]);
    ran(&dir, &words(&build));
    let out = Command::new(&absent_out).arg(&root).output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), OPTIONAL_ABSENT);

    // `none`: grants on, nothing granted, for a `main` with no required one.
    ran(&dir, &words(&granted("check", &["none"], &["all.lsc"])));
    ran(&dir, &words(&granted("run", &["none"], &["all.lsc"])));
    refused(
        &dir,
        &words(&granted("run", &["none", "log"], &["all.lsc"])),
        "`--grant none` grants nothing, so it takes no other grant, but `log` is given too: drop `none`, or the others",
    );
    refused(
        &dir,
        &words(&granted("check", &["none"], &["optional.lsc"])),
        "`main` lists `task`, `log` and `args`, which no `--grant` grants",
    );
    refused(&dir, &words(&granted("check", &["none=x"], &["all.lsc"])), "`none` takes no value");

    // An optional `mem` in a program that splits `mem`: absent without a
    // grant of it (its slot a `mem.split(0)` link), present and split with one.
    let mem = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/programs/optional-capabilities-grants-mem.lsc"),
    )
    .unwrap();
    std::fs::write(dir.join("mem.lsc"), mem).unwrap();
    assert_eq!(
        ran(&dir, &words(&granted("run", &["log"], &["mem.lsc"]))),
        "main: mem absent\ntake: absent\n"
    );
    assert_eq!(
        ran(&dir, &words(&granted("run", &["mem", "log"], &["mem.lsc"]))),
        "split: granted\ntake: granted\n"
    );
    assert_eq!(ran(&dir, &["run", "mem.lsc"]), "split: granted\ntake: granted\n");

    // An optional `env` in a program that makes an `env.with`, where `env`
    // is a value: absent without a grant of it (its slot a deny link, which
    // reads as an empty environment), present with one.
    let env = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/programs/optional-capabilities-grants-env.lsc"),
    )
    .unwrap();
    std::fs::write(dir.join("env.lsc"), env).unwrap();
    assert_eq!(
        ran(&dir, &words(&granted("run", &["log"], &["env.lsc"]))),
        "main: env absent\npeek: absent\nlist: absent\n"
    );
    let present = "with: set\npeek: set\nlist: none\n";
    assert_eq!(ran(&dir, &words(&granted("run", &["env", "log"], &["env.lsc"]))), present);
    assert_eq!(ran(&dir, &["run", "env.lsc"]), present);

    // A required one is still the error, with `args?` in its help; `task`,
    // which cannot be optional, gets no `task?` there.
    refused(
        &dir,
        &words(&granted("check", &["fs.read", "task", "log"], &["optional.lsc"])),
        "or, where `main` can run without it, list `args?`",
    );
    let out = lsc(&dir, &words(&granted("check", &["fs.read", "log", "args"], &["optional.lsc"])));
    let stderr = text(&out.stderr);
    assert!(!out.status.success() && stderr.contains("`main` lists `task`, which no"), "{stderr}");
    assert!(!stderr.contains("task?") && !stderr.contains("can run without"), "{stderr}");
}

#[test]
fn a_net_grant_reaches_its_host_and_port_only() {
    let dial = "fn dial[net, log](port: Port):
  s <= net.connect(\"127.0.0.1\", port, timeout_ms: 5000)
  if s is IoError:
    _ <= log.out(if s is SandboxError: \"sandbox\" else: s.message)
    return
  _ <= log.out(\"connected\")

fn main[net, log, args]():
  n = int.parse(args.list().get(0) ?: \"\")
  if n is int and n >= 1 and n <= 65535: await dial(Port(n))
  else: _ <= log.out(\"no port\")
";
    let dir = workspace("net", &[("dial.lsc", dial)]);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let other = if port == 65535 { port - 1 } else { port + 1 };
    let number = port.to_string();
    for (net, want) in [
        (format!("net.only=127.0.0.1:{port}"), "connected\n"),
        (format!("net.only=127.0.0.1:{other}"), "sandbox\n"),
        (format!("net.only=localhost:{port}"), "sandbox\n"),
        ("net".to_string(), "connected\n"),
    ] {
        let args = granted("run", &[&net, "log", "args"], &["dial.lsc", "--", &number]);
        assert_eq!(ran(&dir, &words(&args)), want, "{net}");
    }
    drop(listener);
}

#[test]
fn a_proc_grant_starts_its_program_only() {
    let start = "fn started[proc, log](path: str):
  p <= proc.start(path, args: [])
  if p is IoError:
    _ <= log.out(path + \": \" + (if p is SandboxError: \"sandbox\" else: p.message))
    return
  _ <= p.wait()
  _ <= log.out(path + \": started\")

fn main[proc, log]():
  await started(\"/bin/echo\")
  await started(\"/bin/pwd\")
";
    let dir = workspace("proc", &[("start.lsc", start)]);
    let only = ran(&dir, &words(&granted("run", &["proc.only=/bin/echo", "log"], &["start.lsc"])));
    assert!(only.contains("/bin/echo: started\n") && only.contains("/bin/pwd: sandbox\n"), "{only}");
    let whole = ran(&dir, &words(&granted("run", &["proc", "log"], &["start.lsc"])));
    assert!(whole.contains("/bin/echo: started\n") && whole.contains("/bin/pwd: started\n"), "{whole}");
}

/// A `proc.only` grant narrows `main`'s `proc`, so each function `main`
/// calls takes its capabilities' values, the hidden grants module's
/// `proc.sandboxWarnings` among them. Its `proc.sandboxSupport()` reads
/// what the kernel can hold of the OS sandbox, which no narrowing limits, so
/// it warns as it does with the whole of `proc`. lsc2 refused the program
/// before it took that value ("lsc2 has no narrowed capability through
/// `sandboxSupport` yet", lower_io.lsc).
#[test]
fn a_proc_grant_leaves_the_sandbox_warnings_as_they_are() {
    let warn = "fn main[proc, log]():
  grants = proc.grantsOf([\"fs.read\", \"net\", \"proc\"], best_effort: true)
  if grants is IoError:
    _ <= log.out(grants.message)
    return
  warnings = proc.sandboxWarnings(grants)
  _ <= log.out(f'${warnings.length()} warnings')
  for warning in warnings:
    _ <= log.out(warning)
";
    let dir = workspace("warnings", &[("warn.lsc", warn)]);
    let whole = ran(&dir, &words(&granted("run", &["proc", "log"], &["warn.lsc"])));
    assert!(whole.contains(" warnings\n"), "{whole}");
    let only = ran(&dir, &words(&granted("run", &["proc.only=/bin/echo", "log"], &["warn.lsc"])));
    assert_eq!(only, whole);
}

/// A flag that takes a value never swallows a grant: `lsc build --home
/// --grant log` and `--home --` before a grant are refused, where
/// the build would otherwise go on with the grant taken as `--home`'s file
/// and none given to `main`. Before
/// the one parse, a second read of lsc2's words refused these as disagreeing; now
/// the one parse is all there is, so `--home` refuses a flag as its value.
/// lsc2's own build form, `lsc2 [flags] x.lsc -o out`, refuses a one-word
/// `--grant=<grant>`, which `--main-grants` or `-o` would take as
/// its file.
#[test]
fn a_flag_that_takes_a_value_never_swallows_a_grant() {
    let dir = workspace("swallowed", &[("files.lsc", FILES)]);
    for words in [
        &["build", "--home", "--grant", "log", "files.lsc", "-o", "out"][..],
        &["build", "--home", "--", "--grant", "log", "files.lsc", "-o", "out"][..],
    ] {
        refused(
            &dir,
            words,
            "--home needs a home file, as `lsc2 --write-home -o <file>` writes one, not the flag",
        );
    }
    // `--` is no file's name but the end of lsc's flags.
    refused(
        &dir,
        &["build", "--home", "--", "--grant", "log", "files.lsc", "-o", "out"],
        "not the flag `--`, which ends lsc's flags; name a file called `--` as `./--`",
    );
    assert!(!dir.join("out").exists(), "a refused build wrote its program");
    // lsc2's own build form takes a grant as two words and splits no flag's
    // value, so a one-word grant is refused there, before `--main-grants`
    // or `-o` can take it as its file and build without the grant.
    for words in [
        &["--main-grants", "--grant=log", "files.lsc", "-o", "out"][..],
        &["files.lsc", "-o", "--grant=log"][..],
        &["--grant=log", "files.lsc", "-o", "out"][..],
        // Before each flag that takes a value, and before the node, js and
        // dom targets' own builds: the refusal comes before dispatch.
        &["--plant-trap", "--grant=log", "files.lsc", "-o", "out"][..],
        &["--dep", "--grant=log", "files.lsc", "-o", "out"][..],
        &["--stamp", "--grant=log", "files.lsc", "-o", "out"][..],
        &["--target", "node", "files.lsc", "-o", "--grant=log"][..],
        &["--target", "js", "files.lsc", "-o", "--grant=log"][..],
        &["--target", "dom", "files.lsc", "-o", "--grant=log"][..],
    ] {
        refused(&dir, words, "lsc2's own build form takes a grant as two words, `--grant log`");
    }
    assert!(!dir.join("out").exists(), "a refused build wrote its program");
    assert!(!dir.join("--grant=log").exists(), "`-o` took the grant as its file");
}

/// lsc2 parses the grants once: `check`, `build` and `run`
/// each take them out of their own words (compiler/lsc2/launch_grants.lsc,
/// `takeLaunchGrants`) and hand that list down to the root program they
/// make, so the grants a build compiles into `main` are the ones its cache
/// keys. No other code of lsc2 parses a grant, and no root program reads
/// the grants from lsc2's words a second time, which could give another
/// list than the command took. It is a textual check of lsc2's sources, a
/// tripwire for the two shapes an earlier version had, not a proof: the behaviour is
/// held by the tests above and by tests/compiler_lsc2_front.rs and
/// tests/compiler_lsc2_build_cache.rs.
#[test]
fn lsc2_parses_the_grants_once() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("compiler/lsc2");
    let mut parses = Vec::new();
    let mut rereads = Vec::new();
    let mut takes = Vec::new();
    let mut files: Vec<PathBuf> =
        std::fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().path()).collect();
    files.sort();
    for path in files {
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if !name.ends_with(".lsc") || name.ends_with(".test.lsc") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        for (index, line) in source.lines().enumerate() {
            let code = comments::before_comment(line);
            let at = format!("compiler/lsc2/{name}:{}: {}", index + 1, line.trim());
            if code.contains("parseLaunchGrant(") && !code.trim_start().starts_with("fn parseLaunchGrant(") {
                parses.push(at.clone());
            }
            if code.contains("takeLaunchGrants(") && !code.trim_start().starts_with("fn takeLaunchGrants(") {
                takes.push(name.clone());
            }
            if code.contains("launch_grants:") && code.contains("args.list()") {
                rereads.push(at);
            }
        }
    }
    assert!(
        parses.len() == 1 && parses[0].contains("launch_grants.lsc:"),
        "lsc2 parses a grant only in `takeLaunchGrants` (launch_grants.lsc), once per command; these lines parse one:\n{}",
        parses.join("\n")
    );
    assert!(
        rereads.is_empty(),
        "a root program gets the grants its command took, handed down, never read again from lsc2's words:\n{}",
        rereads.join("\n")
    );
    // Each command that takes grants takes them in one place: `check`
    // (check_tool.lsc), `build` (driver.lsc), lsc2's own build form
    // (main.lsc) and `run` (run.lsc), each once. A new
    // call site is a second parse of some command's words.
    takes.sort();
    assert_eq!(
        takes,
        ["check_tool.lsc", "driver.lsc", "main.lsc", "run.lsc"],
        "`takeLaunchGrants(` is called once each by check, build, lsc2's own build form and run"
    );
}

/// Waits on SIGTERM through `signals.next()` where it holds `signals`;
/// else sleeps, so a SIGTERM that startup captured for a queue nobody
/// reads would leave it running to `slept`.
const SIGNALS: &str = "fn main[signals?, log, clock]():
  if signals != null:
    _ <= log.out(\"ready present\")
    sig <= signals.next()
    _ <= log.out(\"got \" + (sig ?: \"none\"))
    return
  _ <= log.out(\"ready absent\")
  await clock.sleepMs(20000)
  _ <= log.out(\"slept\")
";

/// `program` started, its first line read, then SIGTERM sent: its exit
/// status and the rest of what it printed. The test fails where it runs
/// on past 10 s.
fn terminated(program: &Path) -> (std::process::ExitStatus, String, String) {
    use std::io::{BufRead, BufReader, Read};
    let mut child = Command::new(program).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    out.read_line(&mut first).unwrap();
    let killed = Command::new("kill").arg("-TERM").arg(child.id().to_string()).status().unwrap();
    assert!(killed.success());
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > std::time::Duration::from_secs(10) {
            let _ = child.kill();
            panic!("{}: SIGTERM did not end it in 10 s", program.display());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let mut rest = String::new();
    out.read_to_string(&mut rest).unwrap();
    (status, first, rest)
}

/// An
/// optional capability no grant gives is absent at startup too. `main`'s
/// `signals?` granted nothing sets up no signal capture, so SIGTERM ends
/// the program as it ends one without `signals`; granted `signals`, the
/// program takes it from `signals.next()`. An absent `args?` and `env?`
/// start no startup copy, and the program runs its absent paths.
#[test]
fn an_absent_optional_capability_is_not_set_up_at_startup() {
    use std::os::unix::process::ExitStatusExt;
    let dir = workspace(
        "startup",
        &[
            ("signals.lsc", SIGNALS),
            (
                "startup.lsc",
                "fn main[args?, env?, log]():
  if args != null:
    _ <= log.out(\"args: \" + (args.list().get(0) ?: \"none\"))
  else:
    _ <= log.out(\"args: absent\")
  raw = env?.getRaw(\"PATH\")
  if env is null:
    _ <= log.out(\"env: absent\")
  elif raw is Bytes:
    _ <= log.out(\"env: set\")
  else:
    _ <= log.out(\"env: unset\")
",
            ),
        ],
    );
    let absent = dir.join("absent");
    let present = dir.join("present");
    let plain = dir.join("plain");
    let build = granted("build", &["log", "clock"], &["signals.lsc", "-o", absent.to_str().unwrap()]);
    ran(&dir, &words(&build));
    let build =
        granted("build", &["signals", "log", "clock"], &["signals.lsc", "-o", present.to_str().unwrap()]);
    ran(&dir, &words(&build));
    ran(&dir, &["build", "signals.lsc", "-o", plain.to_str().unwrap()]);

    let (status, first, rest) = terminated(&absent);
    assert_eq!(first, "ready absent\n");
    assert_eq!(status.signal(), Some(15), "SIGTERM ends it, as without `signals`: {status:?} {rest:?}");
    assert_eq!(rest, "");
    for program in [&present, &plain] {
        let (status, first, rest) = terminated(program);
        assert_eq!(first, "ready present\n", "{}", program.display());
        assert!(status.success(), "{}: {status:?}", program.display());
        assert_eq!(rest, "got term\n", "{}", program.display());
    }

    assert_eq!(
        ran(&dir, &words(&granted("run", &["log"], &["startup.lsc", "--", "word"]))),
        "args: absent\nenv: absent\n"
    );
    assert_eq!(
        ran(&dir, &words(&granted("run", &["args", "env", "log"], &["startup.lsc", "--", "word"]))),
        "args: word\nenv: set\n"
    );
    assert_eq!(ran(&dir, &["run", "startup.lsc", "--", "word"]), "args: word\nenv: set\n");
}

/// Exits 0 where `main` and the call, the task and the closure it makes
/// each hold none of `log?`, `args?`, `stdio?`, `clock?` and `env?`
/// (no `env.with`, so none has a value at run time: only the mask says
/// which), 1 where each holds all, and 2 where they disagree.
const NO_VALUES: &str = "fn anyHeld[log?, args?, stdio?, clock?, env?]() -> bool:
  log != null or args != null or stdio != null or clock != null or env != null

fn main[log?, args?, stdio?, clock?, env?, task]() -> int in 0..255:
  m = log != null or args != null or stdio != null or clock != null or env != null
  a = anyHeld()
  t = task anyHeld()
  b = t.await
  f = n => n > 0 and anyHeld()
  c = f(1)
  if m and a and b and c: return 1
  if m or a or b or c: return 2
  0
";

/// A review finding: optional capabilities with no value at run
/// time, left out by the grants, are absent through a call, a task and a
/// closure, as those with one are (`an_optional_capability_no_grant_gives_is_absent`).
#[test]
fn a_left_out_optional_capability_with_no_value_is_absent_everywhere() {
    let dir = workspace("no-values", &[("novalues.lsc", NO_VALUES)]);
    // Each built, then run, so an exit code is the program's, never lsc's.
    let code = |name: &str, grants: &[&str]| -> Option<i32> {
        let program = dir.join(name);
        let build = granted("build", grants, &["novalues.lsc", "-o", program.to_str().unwrap()]);
        ran(&dir, &words(&build));
        Command::new(&program).output().unwrap().status.code()
    };
    assert_eq!(code("left-out", &["task"]), Some(0), "left out: absent everywhere");
    let all = ["log", "args", "stdio", "clock", "env", "task"];
    assert_eq!(code("granted", &all), Some(1), "granted: present everywhere");
    assert_eq!(code("whole", &[]), Some(1), "no grants: present everywhere");
}

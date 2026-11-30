//! L2.4: `fs.listRaw(dir)` and `env.getRaw(name)` give the exact bytes of
//! names and environment values that are not UTF-8.
//! `fs.list` fails on such a name with an `InvalidDataError`, and so do
//! `fs.listInfo`, `fs.walk` and a `DirHandle`'s `list`, which read
//! `fs.list`'s names, and `env.get` on such a value: text that is not
//! UTF-8 is an error, not replaced characters (AGENTS.md, example 10). Each program runs natively and on
//! node, and both must print the lines pinned here. The listing is
//! Linux's alone: macOS (APFS) refuses a name that is not UTF-8. The
//! environment runs natively everywhere, and on node only on Linux, where
//! node reads the raw environment from /proc/self/environ.
//! tests/programs/raw-names.lsc covers names and values that are UTF-8 on
//! every target.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// node's full path: each run clears the environment, `PATH` included.
fn node() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join("node"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| "node".into())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory under this test binary's temporary directory.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("raw_names")
        .join(format!("{name}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `source` built natively, in its own fresh directory.
fn build_native(name: &str, source: &str) -> PathBuf {
    let dir = fresh(&format!("{name}-build"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let lsc = lsc_test_compiler::path();
    let out = Command::new(lsc)
        .args(["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
    native
}

/// `source` built natively, and for node when node is here and the
/// target is Linux.
fn build(name: &str, source: &str) -> (PathBuf, Option<PathBuf>) {
    let native = build_native(name, source);
    if !cfg!(target_os = "linux") || !node_available() {
        return (native, None);
    }
    let dir = native.parent().unwrap().to_path_buf();
    let src = dir.join(format!("{name}.lsc"));
    let lsc = lsc_test_compiler::path();
    let js = dir.join(format!("{name}.mjs"));
    let out = Command::new(lsc)
        .args([
            "build",
            "--dev",
            "--target",
            "node",
            "--main",
            src.to_str().unwrap(),
            "-o",
            js.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    (native, Some(js))
}

/// Runs `program` with `args` and only the environment `vars`; fails after
/// 30 seconds.
fn run(program: &[&Path], args: &[&OsStr], vars: &[(&OsStr, &OsStr)]) -> Output {
    let mut cmd = Command::new(program[0]);
    cmd.args(&program[1..])
        .args(args)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in vars {
        cmd.env(name, value);
    }
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 30 seconds");
        }
    }
}

/// Runs the build natively and on node; each must exit 0, natively
/// printing `expected` and on node `on_node`.
fn same(
    name: &str,
    built: &(PathBuf, Option<PathBuf>),
    args: &[&OsStr],
    vars: &[(&OsStr, &OsStr)],
    expected: &str,
    on_node: &str,
) {
    let native = run(&[&built.0], args, vars);
    assert!(native.status.success(), "{name}: native: {:?} {}", native.status, text(&native.stderr));
    assert_eq!(text(&native.stdout), expected, "{name}: native");
    if let Some(js) = &built.1 {
        let node = node();
        let out = run(&[&node, js], args, vars);
        assert!(out.status.success(), "{name}: node: {:?} {}", out.status, text(&out.stderr));
        assert_eq!(text(&out.stdout), on_node, "{name}: node");
    }
}

#[cfg(target_os = "linux")]
const LIST: &str = "fn named[fs.read](dir: str) -> int:
  found <= fs.listRaw(dir)
  if found is List<Bytes>: return found.length()
  -1

// The error's member and message, and whether it names `dir` itself.
fn failure(e: IoError, dir: str) -> str:
  member = if e is InvalidDataError: \"InvalidDataError\" else: \"another member\"
  at = if e.path == dir: \"the dir\" else: \"another path\"
  member + \" \" + e.message + \" at \" + at

fn main[fs, args, log]():
  dir = args.list().get(0) ?: \".\"
  raw <= fs.listRaw(dir)
  if raw is List<Bytes>:
    for name in raw:
      print(\"raw \" + name.hex())
  listed <= fs.list(dir)
  if listed is IoError:
    print(\"list \" + failure(listed, dir))
  else:
    for name in listed:
      print(\"list \" + name)
  infos <= fs.listInfo(dir)
  if infos is IoError:
    print(\"listInfo \" + failure(infos, dir))
  else:
    for entry in infos:
      print(\"listInfo \" + entry.name + \" \" + entry.info.size.text())
  for step in fs.walk(dir):
    if step is IoError:
      print(\"walk \" + failure(step, dir))
    else:
      print(\"walk \" + step.name)
  under <= named[fs.under(dir)](dir)
  print(\"under \" + under.text())
";

/// A name that is not UTF-8 keeps its bytes in `fs.listRaw`, sorted by
/// them, and `fs.list` fails on it with an `InvalidDataError` that names
/// the directory, as `fs.listInfo` and `fs.walk` do: none gives a String
/// with U+FFFD in its place. Beside it is the valid name that its U+FFFD
/// would spell (`bad\u{fffd}.txt`, 2 bytes long): the lossy listing gave
/// that name twice, and `fs.listInfo` and `fs.walk` gave the valid
/// file's entry for both, so a caller could take one file for the other
/// (a data-loss case).
#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_utf8_fails_the_listing() {
    let built = build("list", LIST);
    let dir = fresh("list-tree");
    for name in [&b"ok.txt"[..], b"bad\xff.txt", "\u{e9}.txt".as_bytes()] {
        std::fs::write(dir.join(OsStr::from_bytes(name)), "x").unwrap();
    }
    std::fs::write(dir.join("bad\u{fffd}.txt"), "xx").unwrap();
    let failed = "InvalidDataError a name is not UTF-8 at the dir";
    let expected = format!(
        "raw 626164efbfbd2e747874\nraw 626164ff2e747874\nraw 6f6b2e747874\nraw c3a92e747874\n\
         list {failed}\nlistInfo {failed}\nwalk {failed}\nunder 4\n"
    );
    same("list", &built, &[dir.as_os_str()], &[], &expected, &expected);
}

/// Every name UTF-8, a valid U+FFFD among them: `fs.list`, `fs.listInfo`
/// and `fs.walk` give each name as it is, and each entry its own file.
#[cfg(target_os = "linux")]
#[test]
fn a_valid_replacement_character_lists_as_itself() {
    let built = build("list", LIST);
    let dir = fresh("list-utf8");
    std::fs::write(dir.join("ok.txt"), "x").unwrap();
    std::fs::write(dir.join("bad\u{fffd}.txt"), "xx").unwrap();
    std::fs::write(dir.join("\u{e9}.txt"), "xxx").unwrap();
    let expected = "raw 626164efbfbd2e747874\nraw 6f6b2e747874\nraw c3a92e747874\n\
                    list bad\u{fffd}.txt\nlist ok.txt\nlist \u{e9}.txt\n\
                    listInfo bad\u{fffd}.txt 2\nlistInfo ok.txt 1\nlistInfo \u{e9}.txt 3\n\
                    walk bad\u{fffd}.txt\nwalk ok.txt\nwalk \u{e9}.txt\nunder 3\n";
    same("list", &built, &[dir.as_os_str()], &[], expected, expected);
}

#[cfg(target_os = "linux")]
const DIR_LIST: &str = "fn main[fs, args, log]():
  dir = args.list().get(0) ?: \".\"
  d <= fs.openDir(dir, write: false)
  if d is IoError:
    print(\"openDir: \" + d.message)
    return
  listed <= d.list()
  if listed is IoError:
    member = if listed is InvalidDataError: \"InvalidDataError\" else: \"another member\"
    print(\"list \" + member + \" \" + listed.message)
  else:
    for name in listed:
      print(\"list \" + name)
  now d.close()
";

/// A `DirHandle`'s `list` reads with `fs.list`'s code, so a name that is
/// not UTF-8 fails it with an `InvalidDataError` too. Native only: node
/// has no `fs.openDir`.
#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_utf8_fails_a_dir_handle_list() {
    let built = (build_native("dirlist", DIR_LIST), None);
    let dir = fresh("dir-list-tree");
    for name in [&b"ok.txt"[..], b"bad\xff.txt"] {
        std::fs::write(dir.join(OsStr::from_bytes(name)), "x").unwrap();
    }
    let expected = "list InvalidDataError a name is not UTF-8\n";
    same("dirlist", &built, &[dir.as_os_str()], &[], expected, expected);
    let utf8 = fresh("dir-list-utf8");
    std::fs::write(utf8.join("ok.txt"), "x").unwrap();
    same("dirlist", &built, &[utf8.as_os_str()], &[], "list ok.txt\n", "list ok.txt\n");
}

/// lsc's build cache prunes past a name that is not UTF-8 in its folder,
/// which lsc never writes there: under a one-byte limit a build still
/// removes the entries it did not use. The lsc under
/// test is stage 2, built with this tree's runtime, whose `fs.list` fails
/// at such a name. Linux only: APFS refuses one.
#[cfg(target_os = "linux")]
#[test]
fn the_build_cache_prunes_past_a_name_that_is_not_utf8() {
    let dir = fresh("prune");
    std::fs::write(dir.join("main.lsc"), "fn main[log]():\n  _ <= log.out(\"hi\")\n").unwrap();
    let cache = dir.join("cache");
    let build = |args: &[&str], limit: &str| {
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&dir)
            .env("XDG_CACHE_HOME", &cache)
            .env("LSC_BUILD_CACHE_MAX_BYTES", limit)
            // Every entry here is fresh, so the prune's renew-window keep
            // would hold them all: this test is of the prune's walk.
            .env("LSC_CACHE_RENEW_AFTER", "0")
            .env_remove("LSC_BUILD_CACHE")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
    };
    build(&["build", "main.lsc", "-o", "out"], "1000000000");
    build(&["build", "--dev", "main.lsc", "-o", "out"], "1000000000");
    let folder = cache.join("lsc/build");
    std::fs::write(folder.join(OsStr::from_bytes(b"foreign\xff")), "").unwrap();
    let entries = || {
        std::fs::read_dir(&folder)
            .unwrap()
            .filter(|e| {
                let name = e.as_ref().unwrap().file_name();
                let b = name.as_encoded_bytes();
                b.len() == 64 && b.iter().all(u8::is_ascii_hexdigit)
            })
            .count()
    };
    let before = entries();
    build(&["build", "--memory", "128_mib", "main.lsc", "-o", "out"], "1");
    let after = entries();
    assert!(after < before, "the prune kept every entry past the odd name: {before}, then {after}");
}

const ENV: &str = "fn main[env, log]():
  for name in [\"V\", \"W\", \"EMPTY\", \"N\\u{fffd}\", \"LSC_RUN_SCRIPT\", \"MISSING\", \"V=\", \"\"]:
    raw = env.getRaw(name)
    value = env.get(name)
    shown = if raw is Bytes: raw.hex() else: \"null\"
    text = if value is InvalidDataError: \"InvalidDataError \" + value.message else: value catch \"another error\" ?: \"null\"
    print(name + \" raw \" + shown + \" text \" + text)
";

/// A value that is not UTF-8 keeps its bytes in `env.getRaw`, and
/// `env.get` gives an `InvalidDataError` for it, never U+FFFD (AGENTS.md,
/// example 10); a name that is not UTF-8 matches no name in either, since
/// both match a name against each entry's exact bytes; `LSC_RUN_SCRIPT` is
/// in neither. Natively and on node (on Linux, where node reads the exact
/// entries from /proc/self/environ) alike.
#[test]
fn get_raw_keeps_the_bytes_of_a_value_that_is_not_utf8() {
    let built = build("env", ENV);
    same("env", &built, &[], &env_vars(), ENV_EXACT, ENV_EXACT);
}

/// ENV's environment: a value that is not UTF-8 (`V`), one that is (`W`),
/// an empty one, a name that is not UTF-8 and `LSC_RUN_SCRIPT`.
fn env_vars() -> [(&'static OsStr, &'static OsStr); 5] {
    [
        (OsStr::new("V"), OsStr::from_bytes(b"\xc0\xafz")),
        (OsStr::new("W"), OsStr::new("caf\u{e9}")),
        (OsStr::new("EMPTY"), OsStr::new("")),
        (OsStr::from_bytes(b"N\xff"), OsStr::new("1")),
        (OsStr::new("LSC_RUN_SCRIPT"), OsStr::new("/script.lsc")),
    ]
}

/// What ENV prints from the exact entries: natively, and on node on Linux
/// where it reads /proc/self/environ.
const ENV_EXACT: &str = "V raw c0af7a text InvalidDataError the value of V is not UTF-8\n\
                         W raw 636166c3a9 text caf\u{e9}\n\
                         EMPTY raw  text \n\
                         N\u{fffd} raw null text null\n\
                         LSC_RUN_SCRIPT raw null text null\n\
                         MISSING raw null text null\n\
                         V= raw null text null\n \
                         raw null text null\n";

/// On node on Linux where /proc/self/environ can't be read, here under
/// node's permission model with reads allowed for the program alone,
/// `env.getRaw` and `env.get` fall back to node's decoded copy (the
/// `env.getRaw` row and docs/m9-runtime.md): `V` reads as node
/// decoded it, a U+FFFD for each of `\xc0` and `\xaf`, in both, never the
/// error; a name that is not UTF-8 still matches no name, since node's
/// `process.env` holds no entry for it; `LSC_RUN_SCRIPT` is in neither.
/// The control allows /proc/self/environ too and reads the exact entries,
/// so the denied read alone makes the difference.
#[test]
fn node_env_falls_back_to_the_decoded_copy_where_proc_environ_is_denied() {
    let built = build("env-denied", ENV);
    let Some(js) = &built.1 else {
        eprintln!("env-denied: skipped: node runs only on Linux, with node on PATH");
        return;
    };
    // node compares a grant's path as spelled and loads the program by its
    // real path, so the grant and the program both name the real path
    // (tests/node_capabilities.rs, REAL_PATH_RULE).
    let js = &js.canonicalize().unwrap();
    let node = node();
    let allow_js = PathBuf::from(format!("--allow-fs-read={}", js.display()));
    let vars = env_vars();
    let denied = run(&[&node, Path::new("--permission"), &allow_js, js], &[], &vars);
    assert!(denied.status.success(), "env-denied: node: {:?} {}", denied.status, text(&denied.stderr));
    assert_eq!(
        text(&denied.stdout),
        "V raw efbfbdefbfbd7a text \u{fffd}\u{fffd}z\n\
         W raw 636166c3a9 text caf\u{e9}\n\
         EMPTY raw  text \n\
         N\u{fffd} raw null text null\n\
         LSC_RUN_SCRIPT raw null text null\n\
         MISSING raw null text null\n\
         V= raw null text null\n \
         raw null text null\n",
        "env-denied: node, /proc/self/environ denied"
    );
    let allowed = run(
        &[&node, Path::new("--permission"), &allow_js, Path::new("--allow-fs-read=/proc/self/environ"), js],
        &[],
        &vars,
    );
    assert!(
        allowed.status.success(),
        "env-denied: node, control: {:?} {}",
        allowed.status,
        text(&allowed.stderr)
    );
    assert_eq!(text(&allowed.stdout), ENV_EXACT, "env-denied: node, /proc/self/environ allowed");
}

const PRELOADED: &str = "fn main[env, log]():
  for name in [\"P\", \"V\", \"W\", \"R\", \"N\\u{fffd}\", \"M\\u{fffd}\"]:
    value = env.get(name)
    text = if value is InvalidDataError: \"InvalidDataError\" else: value catch \"another error\" ?: \"null\"
    print(name + \" \" + text)
";

/// On node, `env.get` gives the environment as the program found it when
/// it loaded, so a value a `--require` preload set (`P`) or replaced (`V`,
/// whose bytes were not UTF-8, with a value holding a real U+FFFD) reads as
/// the preload left it, as before, and so does a name with U+FFFD that it
/// set (`N\u{fffd}`, even to the startup `N\xff`'s own value, and the new
/// `M\u{fffd}`);
/// a value still decoded from bytes that are not UTF-8 (`W`) is the error,
/// and a real U+FFFD (`R`) is itself. Linux, where node also reads the
/// exact entries.
#[test]
fn node_env_get_reads_what_a_preload_set() {
    let built = build("env-preload", PRELOADED);
    let Some(js) = &built.1 else {
        eprintln!("env-preload: skipped: node runs only on Linux, with node on PATH");
        return;
    };
    let preload = fresh("env-preload-js").join("pre.cjs");
    std::fs::write(
        &preload,
        "process.env.P = \"pre\";\n\
         process.env.V = \"fixed\\uFFFD\";\n\
         process.env[\"N\\uFFFD\"] = \"1\";\n\
         process.env[\"M\\uFFFD\"] = \"new\";\n",
    )
    .unwrap();
    let vars: [(&OsStr, &OsStr); 4] = [
        (OsStr::new("V"), OsStr::from_bytes(b"\xc0\xafz")),
        (OsStr::new("W"), OsStr::from_bytes(b"\xff")),
        (OsStr::new("R"), OsStr::new("a\u{fffd}")),
        (OsStr::from_bytes(b"N\xff"), OsStr::new("1")),
    ];
    let node = node();
    let out = run(&[&node, Path::new("--require"), &preload, js], &[], &vars);
    assert!(out.status.success(), "env-preload: node: {:?} {}", out.status, text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "P pre\nV fixed\u{fffd}\nW InvalidDataError\nR a\u{fffd}\nN\u{fffd} 1\nM\u{fffd} new\n"
    );
}

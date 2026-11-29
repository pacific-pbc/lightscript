//! S1-17's programs and expectations, shared by tests/env_dirs.rs (native)
//! and tests/node_env_dirs.rs (node), so both targets run the same program
//! in the same environments and give the same lines.
#![allow(dead_code)]

#[macro_use]
#[path = "../support/kind_of.rs"]
mod kind_of;

// lsc_test_compiler.rs loads its own copy through lsc2_build.rs; each copy
// is its own module, so clippy's `duplicate_mod` is allowed here.
#[path = "../support/scratch_dirs.rs"]
#[allow(clippy::duplicate_mod)]
pub mod scratch_dirs;

use std::path::{Path, PathBuf};
use std::process::Command;

/// Prints each host fact on its own line, an error as its kind and message.
/// `env.platform` and `env.machine` are read in `show`'s caller, which holds
/// `env`, and in `constants`, which holds no capability.
pub const FACTS_PROGRAM: &str = concat!(
    "\
fn show[log](label: str, r: str | IoError):
  if r is IoError:
    print(f'${label} ${kindOf(r)}: ${r.message}')
    return
  print(f'${label} ${r}')

fn constants() -> str:
  f'${env.platform} ${env.machine}'

fn main[env, log]():
  show(\"cwd\", env.cwd())
  show(\"home\", env.homeDir())
  print(f'temp ${env.tempDir()}')
  show(\"config\", env.configDir())
  show(\"host\", env.hostname())
  print(f'platform ${env.platform}')
  print(f'machine ${env.machine}')
  print(f'constants ${constants()}')
  print(env.platform == \"darwin\" or env.platform == \"linux\")
",
    kind_of!()
);

/// The OS word `env.platform` gives on the host the tests run on.
pub fn platform() -> &'static str {
    if cfg!(target_os = "macos") { "darwin" } else { "linux" }
}

/// The CPU word `env.machine` gives on the host the tests run on.
pub fn machine() -> &'static str {
    if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" }
}

/// The host's name, as uname(2)'s nodename, which is gethostname(3)'s.
pub fn hostname() -> String {
    let out = Command::new("uname").arg("-n").output().expect("uname -n");
    String::from_utf8(out.stdout).unwrap().trim_end_matches('\n').to_string()
}

/// `text` without trailing slashes, but "/" stays "/".
pub fn trimmed(text: &str) -> String {
    let t = text.trim_end_matches('/');
    if t.is_empty() && !text.is_empty() { "/".to_string() } else { t.to_string() }
}

/// The home directory of this process's effective user that the runtime
/// finds, or None. On Linux, `/etc/passwd`'s sixth field for the user's
/// uid, which is all the Linux runtime reads. On macOS, `/etc/passwd`'s,
/// else, for an account that only Directory Services keeps, what
/// runtime/io.lsc's `sessionHome` finds with no libSystem call:
/// /Users/<the session's login name> where the audit user is this user
/// and that folder (followed through a link) is a folder this user owns
/// (`sessionLoginHome`), else the one folder under /Users this user owns
/// with a Library it owns (runtime/darwin.lsc, `usersHome`), else none. A
/// session that a root process started and left as this user keeps root's
/// login name, so it takes the second. Node (`native` false) asks
/// getpwuid (`id -P`'s ninth field).
pub fn account_home(native: bool) -> Option<String> {
    let id = |flag: &str| {
        let out = Command::new("id").arg(flag).output().expect("id");
        String::from_utf8(out.stdout).unwrap().trim_end_matches('\n').to_string()
    };
    let uid = id("-u");
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
    let listed = passwd
        .lines()
        .map(|line| line.split(':').collect::<Vec<_>>())
        .find(|f| f.len() >= 7 && f[2] == uid)
        .map(|f| f[5].to_string());
    let home = match listed {
        Some(home) => home,
        None if cfg!(target_os = "macos") => {
            if !native {
                let home = id("-P").split(':').nth(8)?.to_string();
                return Some(trimmed(&home));
            }
            if let Some(home) = login_home(&uid, &id("-A")) {
                return Some(home);
            }
            let owned = users_owned_by(&uid);
            if owned.len() != 1 {
                return None;
            }
            owned[0].clone()
        }
        None => return None,
    };
    (!home.is_empty() && home.len() < 4096).then(|| trimmed(&home))
}

/// /Users/<login name> where `audit`, `id -A`'s output, names `uid` as the
/// audit user and that path, followed through a link, is a folder `uid`
/// owns (runtime/io.lsc, `sessionLoginHome`); else None.
fn login_home(uid: &str, audit: &str) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let auid = audit.lines().find_map(|l| l.trim().strip_prefix("auid="))?.trim();
    if auid != uid {
        return None;
    }
    let login = Command::new("logname").output().ok()?;
    let login = String::from_utf8(login.stdout).ok()?.trim().to_string();
    if login.is_empty() || login.contains('/') {
        return None;
    }
    let home = format!("/Users/{login}");
    let meta = std::fs::metadata(&home).ok()?;
    (meta.is_dir() && meta.uid().to_string() == uid).then_some(home)
}

/// The folders directly under /Users, not followed through a link, whose
/// owner is `uid` and that hold a Library folder `uid` owns, as
/// /Users/<name> (runtime/darwin.lsc's `usersHome`).
fn users_owned_by(uid: &str) -> Vec<String> {
    use std::os::unix::fs::MetadataExt;
    let Ok(entries) = std::fs::read_dir("/Users") else { return Vec::new() };
    let mut owned: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let meta = std::fs::symlink_metadata(e.path()).ok()?;
            let library = std::fs::symlink_metadata(e.path().join("Library")).ok()?;
            let owned = |m: &std::fs::Metadata| m.is_dir() && m.uid().to_string() == uid;
            (owned(&meta) && owned(&library)).then(|| e.path().to_string_lossy().into_owned())
        })
        .collect();
    owned.sort();
    owned
}

/// One run of `FACTS_PROGRAM`: the variables it is given, on top of the
/// test's own environment or, where `clear`, of none, with `XDG_CONFIG_HOME`
/// removed unless given.
pub struct Case {
    pub name: &'static str,
    pub clear: bool,
    pub vars: Vec<(&'static str, String)>,
    /// `home`'s and `config`'s lines, and `temp`'s value.
    pub home: String,
    pub config: String,
    pub temp: &'static str,
}

/// `label`'s line for a directory, or for the error when there is none.
fn line(label: &str, dir: Option<String>, missing: &str) -> String {
    match dir {
        Some(dir) => format!("{label} {dir}"),
        None => format!("{label} notFound: {missing}"),
    }
}

const NO_HOME: &str = "no home directory: HOME is not set and the account has none";
const NO_CONFIG: &str = "no config directory: no XDG_CONFIG_HOME and no home directory";

/// The account's home and config lines, for a run where `HOME` counts as
/// unset.
fn account_lines(native: bool) -> (String, String) {
    let home = account_home(native);
    let config =
        home.as_ref().map(|h| if h == "/" { "/.config".to_string() } else { format!("{h}/.config") });
    (line("home", home, NO_HOME), line("config", config, NO_CONFIG))
}

/// The environments each target runs `FACTS_PROGRAM` in.
pub fn cases(native: bool) -> Vec<Case> {
    let (account_home, account_config) = account_lines(native);
    let long = format!("/{}", "a".repeat(4096));
    vec![
        // Trailing slashes go; `XDG_CONFIG_HOME` unset gives `HOME`'s.
        Case {
            name: "slashes",
            clear: false,
            vars: vec![("HOME", "/home/someone//".into()), ("TMPDIR", "/var/tmp/lsc-env/".into())],
            home: "home /home/someone".into(),
            config: "config /home/someone/.config".into(),
            temp: "/var/tmp/lsc-env",
        },
        // An absolute `XDG_CONFIG_HOME` wins, on macOS too.
        Case {
            name: "xdg",
            clear: false,
            vars: vec![
                ("HOME", "/home/someone".into()),
                ("XDG_CONFIG_HOME", "/srv/conf/".into()),
                ("TMPDIR", "/tmp".into()),
            ],
            home: "home /home/someone".into(),
            config: "config /srv/conf".into(),
            temp: "/tmp",
        },
        // A relative one is ignored, as the XDG spec says.
        Case {
            name: "relative-xdg",
            clear: false,
            vars: vec![("HOME", "/h".into()), ("XDG_CONFIG_HOME", "conf".into()), ("TMPDIR", "/t".into())],
            home: "home /h".into(),
            config: "config /h/.config".into(),
            temp: "/t",
        },
        // A home of "/" keeps its slash, and its config is "/.config".
        Case {
            name: "root-home",
            clear: false,
            vars: vec![("HOME", "/".into()), ("TMPDIR", "/".into())],
            home: "home /".into(),
            config: "config /.config".into(),
            temp: "/",
        },
        // A one-byte home other than "/" keeps its byte: "~" is not the
        // root, and its config is "~/.config", not "/.config".
        Case {
            name: "tilde-home",
            clear: false,
            vars: vec![("HOME", "~".into()), ("TMPDIR", "/t".into())],
            home: "home ~".into(),
            config: "config ~/.config".into(),
            temp: "/t",
        },
        // Nor is "x/", which is "x" once trimmed.
        Case {
            name: "short-home",
            clear: false,
            vars: vec![("HOME", "x/".into()), ("TMPDIR", "/t".into())],
            home: "home x".into(),
            config: "config x/.config".into(),
            temp: "/t",
        },
        // An empty variable counts as unset.
        Case {
            name: "empty",
            clear: false,
            vars: vec![
                ("HOME", String::new()),
                ("XDG_CONFIG_HOME", String::new()),
                ("TMPDIR", String::new()),
            ],
            home: account_home.clone(),
            config: account_config.clone(),
            temp: "/tmp",
        },
        // So does one of 4096 bytes or more.
        Case {
            name: "long",
            clear: false,
            vars: vec![("HOME", long.clone()), ("XDG_CONFIG_HOME", long.clone()), ("TMPDIR", long)],
            home: account_home.clone(),
            config: account_config.clone(),
            temp: "/tmp",
        },
        // With no environment at all, the account database gives the home.
        Case {
            name: "clear",
            clear: true,
            vars: vec![],
            home: account_home,
            config: account_config,
            temp: "/tmp",
        },
    ]
}

/// The lines `FACTS_PROGRAM` must print for `case`, run in `cwd`.
pub fn expected(case: &Case, cwd: &Path) -> String {
    let cwd = cwd.canonicalize().unwrap();
    let (platform, machine) = (platform(), machine());
    format!(
        "cwd {}\n{}\ntemp {}\n{}\nhost {}\nplatform {platform}\nmachine {machine}\nconstants {platform} {machine}\ntrue\n",
        cwd.display(),
        case.home,
        case.temp,
        case.config,
        hostname()
    )
}

/// Runs `FACTS_PROGRAM`, as each command `program` gives runs it, in each
/// of `cases(native)`, each in its own directory `dir/<name>`, and checks
/// every line.
pub fn check_cases(dir: &Path, native: bool, program: impl Fn() -> Command) {
    for case in cases(native) {
        let cwd = dir.join(case.name);
        std::fs::create_dir_all(&cwd).unwrap();
        let mut command = program();
        command.current_dir(&cwd);
        if case.clear {
            command.env_clear();
        } else {
            command.env_remove("XDG_CONFIG_HOME");
        }
        for (name, value) in &case.vars {
            command.env(name, value);
        }
        let out = command.output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "case {}: {stderr}", case.name);
        assert_eq!(String::from_utf8_lossy(&out.stdout), expected(&case, &cwd), "case {}", case.name);
    }
}

/// The OS's PATH_MAX, which bounds `env.cwd()` on both targets: native's
/// getcwd buffer and node's uv_cwd buffer.
pub fn path_max() -> usize {
    if cfg!(target_os = "macos") { 1024 } else { 4096 }
}

/// Directory names that, under `base` (a real path), make a real path of
/// exactly `length` bytes, each at most 200 bytes.
pub fn names_to_length(base: &Path, length: usize) -> Vec<String> {
    let mut at = base.to_str().unwrap().len();
    assert!(at + 2 <= length, "{} is already {at} bytes", base.display());
    let mut names = Vec::new();
    while at < length {
        // "/" and a name; never leave a single byte, which no name fills.
        let mut size = (length - at - 1).min(200);
        if length - at - 1 - size == 1 {
            size -= 1;
        }
        names.push(format!("{}", (b'a' + (names.len() % 26) as u8) as char).repeat(size));
        at += 1 + size;
    }
    names
}

/// Runs `program` with `HOME=/h`, `TMPDIR=/t` and no `XDG_CONFIG_HOME`, in
/// the directory that `names` make under `base`: a shell makes and enters
/// each in turn, since a path of PATH_MAX bytes or more cannot be named
/// whole, then runs the program there. `cd -P` enters by the relative
/// name: dash's logical `cd` chdirs to the whole path, which fails there.
/// Returns its standard output.
pub fn run_in_nested(base: &Path, names: &[String], program: Command) -> String {
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", "cd \"$1\" || exit 90; shift; while [ \"$1\" != -- ]; do mkdir -p \"$1\" && cd -P \"$1\" || exit 91; shift; done; shift; exec \"$@\"", "sh"])
        .arg(base)
        .args(names)
        .arg("--")
        .arg(program.get_program())
        .args(program.get_args())
        .env("HOME", "/h")
        .env("TMPDIR", "/t")
        .env_remove("XDG_CONFIG_HOME");
    let out = command.output().unwrap();
    assert!(out.status.success(), "{:?}: {}", out.status, String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A new, empty directory `lsc-<test>-<name>-<pid><nanoseconds><count>` in
/// the system temporary directory, for one env-dirs or node-env-dirs test,
/// removed when the test process exits, passed or failed
/// (tests/support/scratch_dirs.rs).
pub fn fresh_in(test: &str, name: &str) -> PathBuf {
    scratch_dirs::fresh(&std::env::temp_dir(), &format!("lsc-{test}-{name}"))
}

/// `env.cwd()` at PATH_MAX: a working directory of PATH_MAX - 1 bytes is
/// its path, and one of PATH_MAX + 1 bytes is "I/O failed" of kind
/// "other", on native and on node alike. `program` gives the command that
/// runs `FACTS_PROGRAM`. The tree past PATH_MAX is removed when the check
/// ends, also when it fails part way.
pub fn check_path_max(dir: &Path, program: impl Fn() -> Command) {
    let base = dir.join("nested");
    let gone = scratch_dirs::RemovedOnDrop(base.clone());
    std::fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let fits = names_to_length(&base, path_max() - 1);
    let mut path = base.clone();
    for name in &fits {
        path.push(name);
    }
    assert_eq!(path.to_str().unwrap().len(), path_max() - 1);
    let out = run_in_nested(&base, &fits, program());
    assert_eq!(out.lines().next(), Some(format!("cwd {}", path.display()).as_str()), "{out}");
    let mut over = fits.clone();
    over.push("x".into());
    let out = run_in_nested(&base, &over, program());
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "cwd other: I/O failed", "{out}");
    assert_eq!(&lines[1..4], ["home /h", "temp /t", "config /h/.config"], "{out}");
    drop(gone);
    assert!(!base.exists(), "{} is left", base.display());
}

/// Removes the directories its arguments name, then prints `env.cwd()`:
/// run in one of them, the second answer must not be the first.
pub const REMOVED_PROGRAM: &str = concat!(
    "\
fn show[log](label: str, r: str | IoError):
  if r is IoError:
    print(f'${label} ${kindOf(r)}: ${r.message}')
    return
  print(f'${label} ${r}')

fn main[env, fs, args, log]():
  show(\"before\", env.cwd())
  for dir in args.list():
    r <= fs.removeDir(dir)
    if r is IoError: print(f'removeDir ${r.message}')
  show(\"after\", env.cwd())
",
    kind_of!()
);

/// `REMOVED_PROGRAM`, as `program` runs it, in a directory it removes: the
/// working directory's path, then "notFound" once it is gone.
pub fn check_removed_while_running(dir: &Path, program: impl Fn() -> Command) {
    let gone = dir.join("gone");
    std::fs::create_dir_all(&gone).unwrap();
    let gone = gone.canonicalize().unwrap();
    let mut command = program();
    command.current_dir(&gone).arg(&gone);
    let out = command.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!(
            "before {}\nafter notFound: I/O failed: no such file or directory (ENOENT)\n",
            gone.display()
        )
    );
}

/// What a check of `source` must say: the error, and a piece of its help
/// ("" for none checked).
pub const MISUSES: &[(&str, &str, &str)] = &[
    ("fn main[env, log]():\n  print(env.home)\n", "unknown field `env.home`", "write `env.homeDir()`"),
    (
        "fn main[env, log]():\n  print(env.home())\n",
        "unknown capability operation `env.home`",
        "write `env.homeDir()`",
    ),
    (
        "fn main[env, log]():\n  print(env.tmpdir())\n",
        "unknown capability operation `env.tmpdir`",
        "write `env.tempDir()`",
    ),
    (
        "fn main[env, log]():\n  print(env.getcwd())\n",
        "unknown capability operation `env.getcwd`",
        "write `env.cwd()`",
    ),
    (
        "fn main[env, log]():\n  print(env.cwd)\n",
        "`env.cwd` is an operation: write `env.cwd()`",
        "`env` has the operations",
    ),
    (
        "fn main[env, log]():\n  print(env.hostname)\n",
        "`env.hostname` is an operation: write `env.hostname()`",
        "",
    ),
    (
        "fn main[env, log]():\n  print(env.configHome())\n",
        "unknown capability operation `env.configHome`",
        "write `env.configDir()`",
    ),
    (
        "fn main[env, log]():\n  print(env.gethostname())\n",
        "unknown capability operation",
        "write `env.hostname()`",
    ),
    ("fn main[log]():\n  print(env.os)\n", "unknown field `env.os`", "the OS is `env.platform`"),
    ("fn main[log]():\n  print(env.arch)\n", "unknown field `env.arch`", "the CPU is `env.machine`"),
    (
        "fn main[log]():\n  print(env.platform())\n",
        "unknown capability operation `env.platform`",
        "`env.platform` is a constant: write it with no `()`",
    ),
    (
        "fn main[log]():\n  print(env.platform == \"macos\")\n",
        "`env.platform` is never \"macos\"",
        "write \"darwin\"; `env.platform` is \"darwin\" or \"linux\"",
    ),
    (
        "fn main[log]():\n  print(\"aarch64\" != env.machine)\n",
        "`env.machine` is never \"aarch64\"",
        "write \"arm64\"; `env.machine` is \"arm64\" or \"x86_64\"",
    ),
    (
        "fn main[log]():\n  print(env.machine == \"amd64\")\n",
        "`env.machine` is never \"amd64\"",
        "write \"x86_64\"",
    ),
    (
        "fn main[log]():\n  print(env.platform == \"win32\")\n",
        "`env.platform` is never \"win32\"",
        "is \"darwin\" or \"linux\"",
    ),
    (
        "fn main[log]():\n  print(env.cwd())\n",
        "`env.cwd` needs `env`; `main` does not hold it",
        "fn main[log, env]():",
    ),
    (
        "fn main[env, log]():\n  d <= env.homeDir()\n  print(d)\n",
        "nothing to wait for: `env.homeDir` does not do I/O",
        "",
    ),
    (
        "fn main[env]():\n  env.setenv(\"A\", \"b\")\n",
        "unknown capability operation `env.setenv`",
        "the environment is read-only",
    ),
    ("fn main[env, log]():\n  print(env.cwd(\"/\"))\n", "takes 0 arguments", ""),
];

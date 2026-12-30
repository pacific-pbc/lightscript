//! Headless Chrome for the tests that run a library build or a page in a
//! browser: tests/ot_lsc.rs (lib/ot's scenario vectors),
//! tests/browser_library.rs (a waiting export past one slice), the
//! tests/dom_* page and membrane tests, and the rest that call `chrome()`.
//! A page writes its result into the DOM between two markers, and
//! `--dump-dom` prints it.
#![allow(dead_code)]

// support/ci.rs, loaded once at each test binary's crate root
// (`#[path = "support/ci.rs"] mod ci;`), avoiding `clippy::duplicate_mod`.
use crate::ci;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// How long Chrome may run one page: the node vectors test's 300 s.
pub const CHROME_LIMIT: Duration = Duration::from_secs(300);

/// Where Chrome for Testing is installed on the Linux hosts and the CI
/// runners (one since Oct 13, four more since Nov 5, every
/// build host since Nov 7): tools/chrome-for-testing/install.lsc, run on the
/// host, fetches the pinned build and links it here.
const CHROME_FOR_TESTING: &str = "/opt/chrome-for-testing/chrome-linux64/chrome";

/// The Chrome for a test that runs one. A missing Chrome fails the test: on
/// Nov 7 2026 a full suite on a build host with none skipped dom_app's
/// page-membrane security tests in 0.019 s, and nothing said so.
///
/// It is `LSC_CHROME` if set, else Google Chrome's macOS path, else the
/// pinned Chrome for Testing in /opt, else the one this host fetched into
/// `chrome_cache()`, else the first of the Linux names that runs
/// `--version`. In /opt and the cache it looks first at the pin's own
/// folder, `<root>/<pin>/chrome-linux64`, then at the link
/// `<root>/chrome-linux64`, so a build of the pin already unpacked is used
/// whichever version the link names (a lane on another pin may have moved
/// it). With none, or when /opt or the cache holds a Chrome for
/// Testing of another version than the pin (the pin moved since), on x86_64 Linux it
/// fetches the pinned build into `chrome_cache()` with
/// tools/chrome-for-testing/install.lsc, run with the lsc under test (from
/// Google's CDN, its sha256 checked; runs at once take turns), and fails the
/// test if that fails. It
/// prints which Chrome, on which host.
///
/// None only when `LSC_SKIP_CHROME=1` asks to skip the Chrome tests on
/// purpose, which it says; on CI (`CI` or `LSC_CI_HOME` set and non-empty)
/// that fails too.
pub fn chrome() -> Option<PathBuf> {
    let ci = ci::on_ci();
    if std::env::var_os("LSC_SKIP_CHROME").is_some_and(|v| v == "1") {
        assert!(
            !ci,
            "LSC_SKIP_CHROME=1 is set on CI (`CI` or `LSC_CI_HOME` is set), where the Chrome tests must run: unset it"
        );
        eprintln!("skipped on purpose: LSC_SKIP_CHROME=1 is set, so this Chrome test does not run");
        return None;
    }
    let chrome = match find_chrome() {
        Some(chrome) => chrome,
        None => fetch_chrome().unwrap_or_else(|why| {
            let fix = if fetchable() {
                "set LSC_CHROME to a Chrome, or run `lsc run tools/chrome-for-testing/install.lsc` on this host"
            } else if cfg!(target_os = "macos") {
                "install Google Chrome in /Applications, or set LSC_CHROME to a Chrome"
            } else {
                "set LSC_CHROME to a Chrome, or run the suite on an x86_64 Linux build host"
            };
            panic!(
                "no Chrome for this test on {}, and none could be fetched: {why}. A missing Chrome fails \
                 the Chrome tests rather than skipping them: {fix}; or set LSC_SKIP_CHROME=1 to skip them \
                 on purpose (not on CI)",
                host_name()
            )
        }),
    };
    eprintln!("Chrome for this test: {} on {}", chrome.display(), host_name());
    Some(chrome)
}

fn find_chrome() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("LSC_CHROME") {
        return Some(PathBuf::from(path));
    }
    let mac = PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    if mac.is_file() {
        return Some(mac);
    }
    // Chrome for Testing in /opt, else in a cache that is this user's own, when it is the pinned
    // build: the pin's own folder first, then the link. Another version is not used: the pinned
    // one is fetched in its place. The cache is looked at (and made) only when /opt has no
    // pinned build.
    let pin = pinned_version();
    let mut stale = false;
    let opt = Path::new(CHROME_FOR_TESTING).parent().and_then(Path::parent).map(Path::to_path_buf);
    let cache = || {
        let cache = chrome_cache();
        ours(&cache).then_some(cache)
    };
    for root in std::iter::once(opt).chain(std::iter::once_with(cache)).flatten() {
        if let Some(chrome) = pinned_under(&root, pin, &mut stale) {
            return Some(chrome);
        }
    }
    if stale && fetchable() {
        return None;
    }
    ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"]
        .map(PathBuf::from)
        .into_iter()
        .find(|name| Command::new(name).arg("--version").output().is_ok_and(|o| o.status.success()))
}

/// The Chrome for Testing `pin` under `root`: `<root>/<pin>/chrome-linux64/chrome`, else the
/// link `<root>/chrome-linux64/chrome`, the first that prints `pin` for `--version`. One that
/// prints another version is not used: it says so, and sets `stale`.
pub fn pinned_under(root: &Path, pin: &str, stale: &mut bool) -> Option<PathBuf> {
    for chrome in [root.join(pin).join("chrome-linux64/chrome"), root.join("chrome-linux64/chrome")] {
        match version_of(&chrome) {
            Some(version) if version == pin => return Some(chrome),
            Some(version) => {
                eprintln!("{} is Chrome {version}, not the pinned {pin}: not used", chrome.display());
                *stale = true;
            }
            None => {}
        }
    }
    None
}

/// The pinned Chrome for Testing version, from tools/chrome-for-testing/install.lsc's
/// `const pinned_version = "<version>"` as the tests were built.
pub fn pinned_version() -> &'static str {
    const INSTALL_LSC: &str =
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/chrome-for-testing/install.lsc"));
    let rest = INSTALL_LSC
        .split("\nconst pinned_version = \"")
        .nth(1)
        .expect("install.lsc declares `const pinned_version`");
    let pin = &rest[..rest.find('"').unwrap_or(rest.len())];
    let parts: Vec<&str> = pin.split('.').collect();
    assert!(
        parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())),
        "tools/chrome-for-testing/install.lsc's pin `const pinned_version = \"…\"` reads as {pin:?}, not a version"
    );
    pin
}

/// The version a Chrome's `--version` prints last ("Google Chrome for Testing 155.0.8059.39 "),
/// when it runs.
fn version_of(chrome: &Path) -> Option<String> {
    let out = Command::new(chrome).arg("--version").output().ok().filter(|o| o.status.success())?;
    String::from_utf8_lossy(&out.stdout).split_whitespace().last().map(str::to_string)
}

/// Whether this host can fetch Chrome for Testing: its linux64 build runs on x86_64 Linux only.
fn fetchable() -> bool {
    cfg!(target_os = "linux") && std::env::consts::ARCH == "x86_64"
}

/// Where a host with no Chrome for Testing in /opt keeps the one the tests
/// fetch: `LSC_CHROME_CACHE` if set, else `~/.cache/chrome-for-testing`, else
/// (a CI runner's home is not writable) `/var/tmp/chrome-for-testing-<user>`
/// (the uid when `USER` is not set; also when a folder above the home cache
/// is one others can write, as a `~/.cache` made under umask 002 is). Made
/// only where a Chrome can be fetched (x86_64 Linux), with `make_dir`. Shared
/// by every lane and test of one user on the host. Only a cache that `ours`
/// approves is used.
pub fn chrome_cache() -> PathBuf {
    if let Some(dir) = std::env::var_os("LSC_CHROME_CACHE") {
        return PathBuf::from(dir);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let dir = PathBuf::from(home).join(".cache/chrome-for-testing");
        if !fetchable() || ((dir.is_dir() || make_dir(&dir).is_ok()) && safe_above(&dir)) {
            return dir;
        }
    }
    let user = std::env::var("USER").ok().filter(|user| !user.is_empty() && !user.contains('/'));
    let user = user.unwrap_or_else(|| {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata("/proc/self").map_or_else(|_| "user".to_string(), |me| me.uid().to_string())
    });
    PathBuf::from(format!("/var/tmp/chrome-for-testing-{user}"))
}

/// Makes `dir` and any missing parents with mode 755, whatever the umask
/// (a umask can take bits away, never add them), so that a new cache under a
/// umask of 002 is not group-writable and `ours` takes it.
fn make_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o755).create(dir)
}

/// Whether `dir` is a folder (not a link) of this process's user that no one
/// else can write to, so that a Chrome in it is one this user put there and
/// not one another user of the host planted, say in /var/tmp. Each folder
/// above it must be this user's or root's, and others may write to it only
/// when it is sticky (as /var/tmp is), so no one else can move `dir` aside
/// and put another in its place. Linux only (it reads the user from
/// /proc/self); elsewhere false.
pub fn ours(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(me) = std::fs::metadata("/proc/self") else {
        return false;
    };
    std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && m.uid() == me.uid() && m.mode() & 0o022 == 0)
        && safe_above(dir)
}

/// Whether every folder above `dir` is this user's or root's, and writable by
/// others only when sticky (`ours`). Linux only; elsewhere false.
fn safe_above(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(me) = std::fs::metadata("/proc/self") else {
        return false;
    };
    let parent = dir.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    parent.canonicalize().is_ok_and(|above| {
        above.ancestors().all(|folder| {
            std::fs::metadata(folder).is_ok_and(|m| {
                (m.uid() == me.uid() || m.uid() == 0) && (m.mode() & 0o022 == 0 || m.mode() & 0o1000 != 0)
            })
        })
    })
}

/// Fetches the pinned Chrome for Testing into `chrome_cache()` with
/// tools/chrome-for-testing/install.lsc, run by the lsc under test
/// (`lsc_test_compiler::path()`, which every test file that loads this
/// module loads beside it), or says why it can't.
fn fetch_chrome() -> Result<PathBuf, String> {
    if !fetchable() {
        return Err(format!(
            "Chrome for Testing is fetched only on x86_64 Linux, and this is {} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
    }
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/chrome-for-testing/install.lsc");
    let cache = chrome_cache();
    make_dir(&cache).map_err(|error| format!("could not make {}: {error}", cache.display()))?;
    // A folder made before under a umask of 002 is group-writable: close that on a folder of ours
    // (not on one named in LSC_CHROME_CACHE, which `ours` refuses instead, saying so).
    if let Some(meta) =
        std::fs::symlink_metadata(&cache).ok().filter(|_| std::env::var_os("LSC_CHROME_CACHE").is_none())
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode();
        if meta.is_dir() && mode & 0o022 != 0 {
            let _ = std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(mode & 0o7755));
        }
    }
    if !ours(&cache) {
        return Err(format!(
            "{} is not this user's own folder, or others can write to it or to a folder above it, so a Chrome \
             in it can't be trusted (set LSC_CHROME_CACHE to a folder of yours)",
            cache.display()
        ));
    }
    eprintln!("fetching the pinned Chrome for Testing {} into {}", pinned_version(), cache.display());
    // A CFT_* override in the developer's shell would install a build that isn't the pin.
    let lsc = super::lsc_test_compiler::path();
    let out = Command::new(lsc)
        .arg("run")
        .arg(&script)
        .arg("--")
        .arg("--root")
        .arg(&cache)
        .env_remove("CFT_VERSION")
        .env_remove("CFT_SHA256")
        .env_remove("CFT_URL")
        .env_remove("CFT_UNZIP")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("could not run {lsc} run {}: {error}", script.display()))?;
    // The pin's own folder, which a lane on another pin can't move as it can the link.
    let pinned = cache.join(pinned_version()).join("chrome-linux64/chrome");
    let chrome = if pinned.is_file() { pinned } else { cache.join("chrome-linux64/chrome") };
    if out.status.success() && chrome.is_file() {
        return Ok(chrome);
    }
    Err(format!(
        "{lsc} run {} -- --root {} failed ({}): {}",
        script.display(),
        cache.display(),
        out.status,
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

/// This host's name, for the line that says where a Chrome test ran.
fn host_name() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .or_else(|| {
            Command::new("hostname").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        })
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "this host".to_string())
}

/// The bytes between `lsc-out:` and `:lsc-end` in Chrome's dumped DOM, which
/// a page writes as hex, so that the HTML serialization of `--dump-dom`
/// cannot change a byte. A page that caught an error writes it between
/// `lsc-error:` and `:lsc-end` instead.
pub fn page_output(dom: &str) -> Result<Vec<u8>, String> {
    let Some(start) = dom.find("lsc-out:") else {
        let error = dom.find("lsc-error:").map(|at| &dom[at..]).unwrap_or(dom);
        return Err(error.to_string());
    };
    let hex = &dom[start + "lsc-out:".len()..];
    let hex = &hex[..hex.find(":lsc-end").ok_or("no end marker")?];
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

/// A fresh folder with a short path for one Chrome, `/tmp/lbh-XXXXXX` (else
/// under the OS temp folder), removed when it is dropped. Chrome makes its
/// singleton socket in a new folder under TMPDIR, and a Unix socket path
/// holds at most 107 bytes. Under the deleted merge queue's main-tests check
/// TMPDIR and `CARGO_TARGET_TMPDIR` were in a run folder deep enough to pass
/// that, and Chrome stopped with "Socket path too long". So Chrome's
/// profile is this folder and its TMPDIR `<folder>/tmp`, wherever the test
/// runs, as the browser host's cdp.mjs did here until it moved out on Nov 28 2026.
pub struct ShortFolder {
    path: PathBuf,
}

impl ShortFolder {
    pub fn new() -> ShortFolder {
        use std::os::unix::fs::DirBuilderExt;
        use std::sync::atomic::{AtomicU64, Ordering};
        static MADE: AtomicU64 = AtomicU64::new(0);
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700);
        let mut last = None;
        for base in [PathBuf::from("/tmp"), std::env::temp_dir()] {
            for _ in 0..100 {
                let nanos = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos() as u64);
                let pid = u64::from(std::process::id()) << 32;
                let count = MADE.fetch_add(1, Ordering::Relaxed) << 48;
                let seed = (nanos ^ pid ^ count).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let path = base.join(format!("lbh-{:06x}", seed >> 40));
                match builder.create(&path) {
                    Ok(()) => {
                        // Made first, so a failure below removes the folder.
                        let folder = ShortFolder { path };
                        std::fs::create_dir(folder.path.join("tmp")).unwrap();
                        return folder;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => {
                        last = Some(error);
                        break;
                    }
                }
            }
        }
        panic!("no short folder for Chrome under /tmp or the OS temp folder: {last:?}")
    }

    /// Chrome's profile, `--user-data-dir`, and its TMPDIR, on `command`.
    pub fn give(&self, command: &mut Command) {
        command.arg(format!("--user-data-dir={}", self.path.display()));
        command.env("TMPDIR", self.path.join("tmp"));
    }
}

impl Drop for ShortFolder {
    /// Removes the folder, retrying while a Chrome helper that outlived a
    /// kill still writes in it, and leaves it after a second.
    fn drop(&mut self) {
        for _ in 0..10 {
            if std::fs::remove_dir_all(&self.path).is_ok() || !self.path.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Runs the page `page` in `directory` in headless Chrome, with a profile
/// of its own in a `ShortFolder` and file access for the page's imports.
/// With `sandbox` false, it passes `--no-sandbox`.
pub fn chrome_dump_page(chrome: &Path, directory: &Path, page: &str, sandbox: bool) -> Output {
    chrome_dump_page_with(chrome, directory, page, sandbox, &[])
}

/// `chrome_dump_page` with `extra` arguments before `--dump-dom`.
pub fn chrome_dump_page_with(
    chrome: &Path,
    directory: &Path,
    page: &str,
    sandbox: bool,
    extra: &[&str],
) -> Output {
    let url = format!("file://{}", directory.join(page).display());
    chrome_dump_url_with(chrome, directory, &url, sandbox, extra)
}

/// `chrome_dump_page_with` for any URL, as a page a test serves over
/// loopback HTTP (tests/dom_membrane.rs). Chrome's home is in `directory`,
/// its profile and TMPDIR in a `ShortFolder`.
pub fn chrome_dump_url_with(
    chrome: &Path,
    directory: &Path,
    url: &str,
    sandbox: bool,
    extra: &[&str],
) -> Output {
    let profile = ShortFolder::new();
    let output = chrome_dump_in(Command::new(chrome), directory, url, sandbox, extra, &profile);
    drop(profile);
    output
}

/// The stderr substring Chrome prints when a Linux kernel refuses its sandbox
/// (as on Ubuntu 24.04 with unprivileged user namespaces disabled).
pub const NO_USABLE_SANDBOX: &str = "No usable sandbox";

/// Runs `attempt(true)` (with Chrome's sandbox) and, if it fails while Chrome's
/// stderr contains [`NO_USABLE_SANDBOX`], retries once with `attempt(false)`
/// (`--no-sandbox`).
///
/// `attempt` must stop Chrome and return `(outcome, stderr)` for that run.
/// On success, returns `Ok((value, stderr))`; on failure, returns `Err`
/// formatted as `"{err}\nstderr:\n{stderr}"`.
pub fn retry_without_sandbox<T>(
    mut attempt: impl FnMut(bool) -> (Result<T, String>, String),
) -> Result<(T, String), String> {
    let (outcome, stderr) = attempt(true);
    let (outcome, stderr) = match outcome {
        Ok(value) => return Ok((value, stderr)),
        Err(_) if stderr.contains(NO_USABLE_SANDBOX) => attempt(false),
        Err(e) => return Err(format!("{e}\nstderr:\n{stderr}")),
    };
    match outcome {
        Ok(value) => Ok((value, stderr)),
        Err(e) => Err(format!("{e}\nstderr:\n{stderr}")),
    }
}

/// Runs `attempt(true)` (with Chrome's sandbox) and, if Chrome's stderr
/// contains [`NO_USABLE_SANDBOX`], retries once with `attempt(false)`
/// (`--no-sandbox`).
pub fn retry_output_without_sandbox(mut attempt: impl FnMut(bool) -> Output) -> Output {
    let run = attempt(true);
    if String::from_utf8_lossy(&run.stderr).contains(NO_USABLE_SANDBOX) {
        return attempt(false);
    }
    run
}

/// `run_url` with a profile the caller keeps, so that one Chrome after
/// another shares its service workers, caches and storage
/// (tests/dom_offline.rs).
pub fn run_url_in(chrome: &Path, directory: &Path, url: &str, profile: &ShortFolder) -> Output {
    const BUDGET: &str = "--virtual-time-budget=100000000";
    retry_output_without_sandbox(|sandbox| {
        chrome_dump_in(Command::new(chrome), directory, url, sandbox, &[BUDGET], profile)
    })
}

fn chrome_dump_in(
    mut command: Command,
    directory: &Path,
    url: &str,
    sandbox: bool,
    extra: &[&str],
    profile: &ShortFolder,
) -> Output {
    command.args([
        "--headless=new",
        "--disable-gpu",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-extensions",
        "--allow-file-access-from-files",
    ]);
    profile.give(&mut command);
    // Chrome keeps its crash database under `HOME`. A CI runner's home
    // is not writable, and there Chrome stops at once with
    // "chrome_crashpad_handler: --database is required": give it a home in
    // the test's directory.
    let home = directory.join("chrome-home");
    std::fs::create_dir_all(&home).unwrap();
    command.env("HOME", &home);
    if !sandbox {
        command.arg("--no-sandbox");
    }
    command.args(extra);
    command.arg("--dump-dom").arg(url);
    dump_then_stop(command)
}

/// Runs a page whose script goes on after the load event, for top-level
/// `await`s: `--dump-dom` alone dumps at the load event, which does not wait
/// for them. Under a virtual time budget Chrome dumps once the budget is
/// spent, and spends it at once when the page is idle, so the dump comes
/// when the page has nothing left to run. 100,000 s of virtual time ran a
/// page of 100,000 steps in 1.3 s by the clock (one of our hosts, Nov 5 2026);
/// `CHROME_LIMIT` still bounds the run. The page's `performance.now()` and
/// timers run on virtual time.
///
/// Run once more without the sandbox if a Linux kernel refuses Chrome's
/// ("No usable sandbox", as on Ubuntu 24.04 with unprivileged user
/// namespaces off): the page is the test's own file, and loads nothing
/// from the network.
pub fn run_page(chrome: &Path, directory: &Path, page: &str) -> Output {
    let url = format!("file://{}", directory.join(page).display());
    run_url(chrome, directory, &url)
}

/// `run_page` for any URL, with Chrome's home in `directory`. Virtual
/// time does not pass while a load is pending, so a page served from a
/// loopback server is dumped once its fetches are done too.
pub fn run_url(chrome: &Path, directory: &Path, url: &str) -> Output {
    const BUDGET: &str = "--virtual-time-budget=100000000";
    retry_output_without_sandbox(|sandbox| chrome_dump_url_with(chrome, directory, url, sandbox, &[BUDGET]))
}

/// Runs Chrome until it has written the whole DOM (`</html>`), then gives
/// it 5 s to exit and kills it if it has not. On this Mac, under load,
/// Chrome once wrote the DOM in seconds and then did not exit for minutes.
/// The test reads only standard output, so a kill after `</html>` loses
/// nothing. Fails the test after `CHROME_LIMIT`.
pub fn dump_then_stop(mut command: Command) -> Output {
    use std::io::Read;
    use std::process::Stdio;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let stdout = Arc::new(Mutex::new(Vec::new()));
    let reader = {
        let stdout = Arc::clone(&stdout);
        let mut pipe = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            let mut chunk = [0u8; 65536];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                stdout.lock().unwrap().extend_from_slice(&chunk[..n]);
            }
        })
    };
    let mut pipe = child.stderr.take().unwrap();
    let stderr = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes).ok();
        bytes
    });
    let deadline = Instant::now() + CHROME_LIMIT;
    let mut dumped: Option<Instant> = None;
    let mut killed = false;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if dumped.is_none() && String::from_utf8_lossy(&stdout.lock().unwrap()).contains("</html>") {
            dumped = Some(Instant::now());
        }
        let stop = dumped.is_some_and(|at| at.elapsed() > Duration::from_secs(5));
        if stop || Instant::now() > deadline {
            child.kill().ok();
            let status = child.wait().unwrap();
            if !stop {
                panic!("headless Chrome ran a page longer than {CHROME_LIMIT:?}");
            }
            killed = true;
            break status;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    // After a kill, Chrome's helper processes can hold the pipes open: take
    // what was read rather than wait for their end.
    if !killed {
        reader.join().unwrap();
    }
    let stdout = stdout.lock().unwrap().clone();
    let stderr = if killed { b"(killed 5 s after the DOM dump)".to_vec() } else { stderr.join().unwrap() };
    Output { status, stdout, stderr }
}

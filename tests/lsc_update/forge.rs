//! The fake forge and asset host on 127.0.0.1, the fake lsc releases and a
//! temporary install root, shared by tests/lsc_update.rs and
//! tests/lsc_pin_upgrade.rs. The releases are fake lsc binaries, built from
//! tests/lsc_update/fake_lsc.lsc: each prints `lsc <its commit>` for
//! `--version` and `ok` for `run`.
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[path = "../support/sha256.rs"]
mod sha256;

/// A dummy forge token: the fake forge requires it, and no output, process
/// argument or environment value may hold it.
pub const TOKEN: &str = "dummy-update-token-not-a-secret-7c41d2e9";
pub const MAIN: &str = "abcdef0123456789abcdef0123456789abcdef01";
pub const A: &str = "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1";
pub const B: &str = "b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2";
const PLACEHOLDER: &[u8] = b"2222222222222222222222222222222222222222";
pub const API: &str = "/api/v1/repos/owner/lightscript";

/// The forge request `lsc update` makes to prove `commit` is on main: its
/// commits that main lacks, by ids (never a compare, which the forge
/// resolves by branch or tag name first).
pub fn lacks_target(commit: &str) -> String {
    format!("{API}/commits?sha={commit}&not={MAIN}&limit=1&page=1&stat=false&verification=false&files=false")
}

/// This machine's release target, as `lsc update` computes it.
pub const TARGET: &str = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    "x86_64-unknown-linux-gnu"
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    "aarch64-unknown-linux-gnu"
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "aarch64-apple-darwin"
} else {
    "x86_64-apple-darwin"
};

#[derive(Clone)]
pub struct Reply {
    pub status: u16,
    pub body: Arc<Vec<u8>>,
    /// Send the full Content-Length, then only half the body, then close:
    /// an interrupted download.
    pub cut: bool,
    /// A `302 Found` to this URL, with no body.
    pub location: Option<String>,
}

pub fn ok(body: impl Into<Vec<u8>>) -> Reply {
    Reply { status: 200, body: Arc::new(body.into()), cut: false, location: None }
}

pub fn redirect(location: &str) -> Reply {
    Reply { status: 302, body: Arc::new(Vec::new()), cut: false, location: Some(location.to_string()) }
}

#[derive(Default)]
pub struct State {
    pub routes: HashMap<String, Reply>,
    /// Each request's target and Authorization header, in order.
    pub seen: Vec<(String, Option<String>)>,
    /// When set, a request without `Authorization: token <it>` gets 401.
    pub token: Option<String>,
    /// A request for this target waits while it is set.
    pub hold: Option<String>,
}

/// A fake HTTP/1.1 server: the forge, or the asset host.
pub struct Server {
    pub origin: String,
    pub state: Arc<Mutex<State>>,
}

impl Server {
    pub fn start(token: Option<&str>) -> Server {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(State { token: token.map(str::to_string), ..State::default() }));
        let shared = Arc::clone(&state);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = Arc::clone(&shared);
                std::thread::spawn(move || answer(stream, &state));
            }
        });
        Server { origin: format!("http://127.0.0.1:{port}"), state }
    }

    pub fn route(&self, target: &str, reply: Reply) {
        self.state.lock().unwrap().routes.insert(target.to_string(), reply);
    }

    pub fn seen(&self) -> Vec<String> {
        self.state.lock().unwrap().seen.iter().map(|(target, _)| target.clone()).collect()
    }

    pub fn authorizations(&self) -> Vec<Option<String>> {
        self.state.lock().unwrap().seen.iter().map(|(_, auth)| auth.clone()).collect()
    }

    pub fn hold(&self, target: Option<&str>) {
        self.state.lock().unwrap().hold = target.map(str::to_string);
    }
}

fn answer(mut stream: TcpStream, state: &Mutex<State>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let mut head = Vec::new();
    let mut buffer = [0u8; 4096];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(read) => head.extend_from_slice(&buffer[..read]),
        }
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let target = head.split(' ').nth(1).unwrap_or("").to_string();
    let auth = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("authorization").then(|| value.trim().to_string())
    });
    let (reply, token) = {
        let mut state = state.lock().unwrap();
        state.seen.push((target.clone(), auth.clone()));
        (state.routes.get(&target).cloned(), state.token.clone())
    };
    let deadline = Instant::now() + Duration::from_secs(120);
    while state.lock().unwrap().hold.as_deref() == Some(target.as_str()) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let wanted = token.as_ref().map(|token| format!("token {token}"));
    let reply = match wanted {
        // As Forgejo does, the refusal repeats the token it refused.
        Some(wanted) if auth.as_deref() != Some(wanted.as_str()) => Reply {
            status: 401,
            body: Arc::new(
                format!("{{\"message\":\"bad token: {}\"}}", auth.unwrap_or_default()).into_bytes(),
            ),
            cut: false,
            location: None,
        },
        _ => reply.unwrap_or(Reply {
            status: 404,
            body: Arc::new(b"{\"message\":\"not found\"}".to_vec()),
            cut: false,
            location: None,
        }),
    };
    let reason = match reply.status {
        200 => "OK",
        302 => "Found",
        401 => "Unauthorized",
        _ => "Not Found",
    };
    let length = reply.body.len();
    let sent = if reply.cut { length / 2 } else { length };
    let location = reply.location.as_ref().map(|to| format!("Location: {to}\r\n")).unwrap_or_default();
    let header = format!(
        "HTTP/1.1 {} {reason}\r\n{location}Content-Length: {length}\r\nConnection: close\r\n\r\n",
        reply.status
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(&reply.body[..sent]);
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Both);
}

/// The lsc whose `update` and `pin` these tests run: the test crate that
/// includes this file names it as `crate::lsc_under_test()`. That is the
/// lsc `lsc_test_compiler::path()` names for tests/lsc_update.rs and
/// tests/lsc_pin_upgrade.rs (`LSC_TEST_COMPILER`, else a Rust `lsc` this
/// cargo build made, where one is built, which Cargo.toml no longer does,
/// else lsc's stage 2; tests/support/lsc_test_compiler.rs),
/// and lsc-bound (tests/support/lsc.rs) for tests/compiler_lsc_update.rs,
/// which runs both files' tests again. The fake releases are built by
/// `lsc_test_compiler::path()` either way (`fake_lsc`).
pub fn tool() -> PathBuf {
    crate::lsc_under_test()
}

/// The fake lsc, built once per test run, with the placeholder commit.
pub fn fake_lsc() -> &'static [u8] {
    static FAKE: OnceLock<Vec<u8>> = OnceLock::new();
    FAKE.get_or_init(|| {
        let dir = fresh_dir("fake-lsc");
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/lsc_update/fake_lsc.lsc");
        let exe = dir.join("fake");
        let output = Command::new(super::lsc_test_compiler::path())
            .arg("build")
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "lsc build fake_lsc.lsc failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        std::fs::read(&exe).unwrap()
    })
}

/// `binary` with a fresh ad-hoc code signature on macOS. arm64 macOS kills a
/// Mach-O whose bytes no longer match its signature (exit 137, no output),
/// and the placeholder patch changes them; a real release is signed when it
/// is linked. On Linux, `binary` as it is.
fn resigned(binary: Vec<u8>) -> Vec<u8> {
    if !cfg!(target_os = "macos") {
        return binary;
    }
    let dir = fresh_dir("fake-lsc-sign");
    let exe = dir.join("fake");
    std::fs::write(&exe, &binary).unwrap();
    let output =
        Command::new("/usr/bin/codesign").args(["--force", "--sign", "-"]).arg(&exe).output().unwrap();
    assert!(output.status.success(), "codesign failed:\n{}", String::from_utf8_lossy(&output.stderr));
    std::fs::read(&exe).unwrap()
}

/// One release: its binary and what the manifest and the hash list say.
pub struct Release {
    /// `lsc`, or `lsc2` for an lsc2 release: the prefix of its tag and of
    /// its assets.
    pub stream: &'static str,
    pub commit: String,
    pub version: String,
    pub binary: Arc<Vec<u8>>,
    /// The manifest's sha256 and size.
    pub sha256: String,
    pub bytes: usize,
    /// The hash list's sha256, or no line.
    pub listed: Option<String>,
    /// Commits the release has that main lacks: 0 when it is on main.
    pub ahead: u32,
    pub cut: bool,
    /// Other available targets and their sha256, in the manifest and the
    /// hash list: never downloaded on this machine.
    pub others: Vec<(String, String)>,
    /// The manifest's signed `sequence` and `keys`, where the release bot
    /// writes them, after `tag` (docs/update.md, "Signed manifests"), or
    /// none.
    pub sequence: Option<u64>,
    pub keys: Option<Vec<String>>,
}

impl Release {
    /// A fake lsc whose `--version` prints `lsc <commit>`.
    pub fn fake(commit: &str) -> Release {
        let mut binary = fake_lsc().to_vec();
        let mut replaced = 0;
        let mut at = 0;
        while let Some(found) = binary[at..].windows(PLACEHOLDER.len()).position(|w| w == PLACEHOLDER) {
            binary[at + found..at + found + PLACEHOLDER.len()].copy_from_slice(commit.as_bytes());
            at += found + PLACEHOLDER.len();
            replaced += 1;
        }
        assert!(replaced > 0, "the fake lsc holds no placeholder commit");
        Release::of(commit, commit, resigned(binary))
    }

    pub fn of(commit: &str, version: &str, binary: Vec<u8>) -> Release {
        let sha256 = sha256::hex(&sha256::digest(&binary));
        Release {
            stream: "lsc",
            commit: commit.to_string(),
            version: version.to_string(),
            bytes: binary.len(),
            binary: Arc::new(binary),
            listed: Some(sha256.clone()),
            sha256,
            ahead: 0,
            cut: false,
            others: Vec::new(),
            sequence: None,
            keys: None,
        }
    }

    /// This release with the signed `sequence` and `keys` given.
    pub fn ordered(mut self, sequence: u64, keys: &[&str]) -> Release {
        self.sequence = Some(sequence);
        self.keys = Some(keys.iter().map(|key| key.to_string()).collect());
        self
    }

    pub fn tag(&self) -> String {
        format!("{}-{}", self.stream, &self.commit[..8])
    }

    pub fn asset(&self) -> String {
        format!("{}-{TARGET}", self.stream)
    }

    pub fn manifest(&self, assets: &Server) -> String {
        let mut others = String::new();
        for (target, sha256) in &self.others {
            others += &format!(
                r#"
    {{
      "target": "{target}",
      "status": "available",
      "asset": "{stream}-{target}",
      "bytes": {bytes},
      "sha256": "{sha256}",
      "url": "{origin}/owner/lightscript/releases/download/{tag}/{stream}-{target}",
      "needs": {{}}
    }},"#,
                stream = self.stream,
                bytes = self.bytes,
                origin = assets.origin,
                tag = self.tag(),
            );
        }
        let mut order = String::new();
        if let Some(sequence) = self.sequence {
            order += &format!("  \"sequence\": {sequence},\n");
        }
        if let Some(keys) = &self.keys {
            let keys: Vec<String> = keys.iter().map(|key| format!("\"{key}\"")).collect();
            order += &format!("  \"keys\": [{}],\n", keys.join(", "));
        }
        format!(
            r#"{{
  "schema": 1,
  "version": "{version}",
  "commit": "{commit}",
  "tree": "{tree}",
  "tag": "{tag}",
{order}  "targets": [
    {{
      "target": "{TARGET}",
      "status": "available",
      "asset": "{asset}",
      "bytes": {bytes},
      "sha256": "{sha256}",
      "url": "{origin}/owner/lightscript/releases/download/{tag}/{asset}",
      "needs": {{"clang": "16 or later, for build and run"}}
    }},{others}
    {{"target": "riscv64gc-unknown-linux-gnu", "status": "unavailable", "reason": "no build host"}}
  ],
  "provenance": {{"source": "https://forge.example.com/owner/lightscript/commit/{commit}", "builder": "a test"}}
}}
"#,
            version = self.version,
            commit = self.commit,
            tree = "7".repeat(40),
            tag = self.tag(),
            asset = self.asset(),
            bytes = self.bytes,
            sha256 = self.sha256,
            origin = assets.origin,
        )
    }
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A new folder under cargo's test temp folder, never used before.
pub fn fresh_dir(name: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lsc-update")
        .join(format!("{name}-{}-{n}", std::process::id()));
    // A PID repeats across runs (a PID namespace, or wrap-around), and the
    // folder of an earlier run then holds an install: start from nothing.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A fake forge and asset host, a token file, and an install root.
pub struct Setup {
    pub work: PathBuf,
    pub root: PathBuf,
    pub token_file: PathBuf,
    /// A release-key list with no key, which `lsc` names in
    /// LSC_UPDATE_RELEASE_KEYS (`no_keys`).
    pub no_keys: PathBuf,
    pub forge: Server,
    pub assets: Server,
}

impl Setup {
    pub fn new(name: &str) -> Setup {
        Setup::in_dir(fresh_dir(name))
    }

    pub fn in_dir(work: PathBuf) -> Setup {
        let token_file = work.join("forge-token");
        std::fs::write(&token_file, format!("{TOKEN}\n")).unwrap();
        std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let no_keys = work.join("no-release-keys");
        std::fs::write(&no_keys, "# no release key: this lsc checks no signature\n").unwrap();
        let root = work.join("root");
        let (forge, assets) = (Server::start(Some(TOKEN)), Server::start(None));
        Setup { work, root, token_file, no_keys, forge, assets }
    }

    /// Serves `releases` at main, with `promoted` in the promoted pointer.
    pub fn publish(&self, releases: &[&Release], promoted: Option<&Release>) {
        self.forge
            .route(&format!("{API}/branches/main"), ok(format!("{{\"commit\":{{\"id\":\"{MAIN}\"}}}}")));
        let promoted_target = format!("{API}/raw/release-hashes/promoted?ref={MAIN}");
        match promoted {
            Some(release) => {
                self.forge.route(&promoted_target, ok(format!("# promoted\n{}\n", release.tag())))
            }
            None => self.forge.state.lock().unwrap().routes.retain(|target, _| target != &promoted_target),
        }
        let mut list = String::from("# sha256 of each asset\n");
        for release in releases {
            let tag = release.tag();
            let manifest = format!("{API}/raw/release-hashes/releases/{tag}.json?ref={MAIN}");
            self.forge.route(&manifest, ok(release.manifest(&self.assets)));
            // The release's commits that main lacks, read by ids (`ahead` of them).
            let lacks =
                (0..release.ahead).map(|n| format!("{{\"sha\":\"{:040x}\"}}", n + 1)).collect::<Vec<_>>();
            self.forge.route(&lacks_target(&release.commit), ok(format!("[{}]", lacks.join(","))));
            if let Some(listed) = &release.listed {
                list += &format!("{listed}  {}  {tag}\n", release.asset());
            }
            for (target, sha256) in &release.others {
                list += &format!("{sha256}  {}-{target}  {tag}\n", release.stream);
            }
            list += &format!("{}  SHA256SUMS  {tag}\n", "0".repeat(64));
            let reply =
                Reply { status: 200, body: Arc::clone(&release.binary), cut: release.cut, location: None };
            self.assets
                .route(&format!("/owner/lightscript/releases/download/{tag}/{}", release.asset()), reply);
        }
        self.forge.route(&format!("{API}/raw/release-hashes/lsc.sha256?ref={MAIN}"), ok(list));
    }

    /// `lsc` against the fake forge, in the work folder, with no argument,
    /// and HOME the work folder, where the fake lsc reads its controls.
    /// It trusts no release key: LSC_UPDATE_RELEASE_KEYS names `no_keys`,
    /// so it checks no signature and warns, as every lsc built before the
    /// first key. Since lsc carries the release keys
    /// (compiler/lsc/release-keys), whose private halves never leave KMS, no
    /// fake release could install otherwise. A test of signatures names its
    /// own list, and one of lsc's own keys removes the variable.
    pub fn lsc(&self) -> Command {
        let mut command = Command::new(tool());
        command
            .current_dir(&self.work)
            .env("LSC_UPDATE_ROOT", &self.root)
            .env("LSC_UPDATE_FORGE", &self.forge.origin)
            .env("LSC_UPDATE_REPO", "owner/lightscript")
            .env("LSC_UPDATE_TOKEN_FILE", &self.token_file)
            .env("LSC_UPDATE_RELEASE_KEYS", &self.no_keys)
            .env("HOME", &self.work)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    /// Makes the fake lsc's smoke test (`run`) fail, or pass again. lsc
    /// runs a new binary's checks with only PATH, HOME and TMPDIR from its
    /// environment (compiler/lscinstall/checks.lsc, `runLimited`), so the
    /// fake reads a file in the HOME `lsc` gives it, the work folder.
    pub fn fake_smoke_fails(&self, fails: bool) {
        let file = self.work.join("fake-lsc-smoke-fails");
        if fails {
            std::fs::write(&file, "").unwrap();
        } else if file.exists() {
            std::fs::remove_file(&file).unwrap();
        }
    }

    /// Makes the fake lsc's `--version` print `lsc wrong` unless its own
    /// path holds `only`, or right everywhere again with `None`
    /// (`fake_smoke_fails` says why a file).
    pub fn fake_version_only_in(&self, only: Option<&str>) {
        let file = self.work.join("fake-lsc-version-only-in");
        match only {
            Some(text) => std::fs::write(&file, text).unwrap(),
            None if file.exists() => std::fs::remove_file(&file).unwrap(),
            None => {}
        }
    }

    /// Makes the fake lsc's `--version` print `lsc 0.1.0 (<commit>)`, the
    /// semver form (fake_lsc.lsc), or `lsc <commit>` again.
    pub fn fake_version_semver(&self, on: bool) {
        let file = self.work.join("fake-lsc-version-semver");
        if on {
            std::fs::write(&file, "").unwrap();
        } else if file.exists() {
            std::fs::remove_file(&file).unwrap();
        }
    }

    /// `lsc update <args>`.
    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = self.lsc();
        command.arg("update").args(args);
        command
    }

    pub fn run(&self, args: &[&str]) -> Output {
        finish(self.command(args).spawn().unwrap())
    }

    pub fn current(&self) -> Option<String> {
        link(&self.root.join("current"))
    }

    pub fn previous(&self) -> Option<String> {
        link(&self.root.join("previous"))
    }

    pub fn versions(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.root.join("versions"))
            .map(|dir| dir.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    pub fn staging(&self) -> usize {
        std::fs::read_dir(self.root.join("staging")).map(|dir| dir.count()).unwrap_or(0)
    }

    pub fn asset_downloads(&self) -> usize {
        self.assets.seen().len()
    }

    /// `bin/lsc --version`, run from a fresh folder.
    pub fn entry_version(&self) -> String {
        let dir = fresh_dir("elsewhere");
        let output =
            Command::new(self.root.join("bin/lsc")).arg("--version").current_dir(&dir).output().unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }
}

/// Reads all of `pipe`, if piped, on a thread of its own.
fn drain(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            pipe.read_to_end(&mut bytes).ok();
        }
        bytes
    })
}

/// Waits for `child`, killed after four minutes, and checks that its output
/// holds no token. Its pipes are read while it runs, not after: a child
/// that writes more than a pipe holds (8 KiB on a loaded CI host, where
/// the user's pipes pass `fs.pipe-user-pages-soft`) would otherwise block
/// until the kill (tests/cpu_limit's `backstopped`).
pub fn finish(mut child: Child) -> Output {
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let deadline = Instant::now() + Duration::from_secs(240);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            break child.wait().unwrap();
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let output = Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() };
    for stream in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(stream);
        assert!(!text.contains(TOKEN) && !text.contains("wrong-token"), "lsc printed a token:\n{text}");
    }
    output
}

pub fn succeeded(output: &Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The error of a failed run.
pub fn failed(output: &Output) -> String {
    assert!(!output.status.success(), "lsc succeeded:\n{}", String::from_utf8_lossy(&output.stdout));
    assert_eq!(output.status.code(), Some(1));
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Changes the file at `path` to hold `bytes`, with the mode it has now:
/// a new file beside it, renamed over it. The tests change a kept binary
/// this way because lsc ran it a moment before. On Linux 6.17 and later,
/// the binary of a program that started threads can still be denied for
/// writing after its parent has reaped it, so opening it for writing can
/// fail with "Text file busy" (ETXTBSY; forge issue 5243, and
/// lsc_update.rs, `a_binary_that_just_ran_can_be_changed_at_once`). A
/// rename needs no write access to that binary. lsc reads the path, so it
/// sees the same bytes and the same mode as from a change in place.
pub fn replace_file(path: &Path, bytes: &[u8]) {
    let mode = std::fs::metadata(path).unwrap().permissions().mode() & 0o7777;
    let name = path.file_name().unwrap().to_string_lossy();
    let new = path.with_file_name(format!(".{name}.replacing-{}", std::process::id()));
    std::fs::write(&new, bytes).unwrap();
    std::fs::set_permissions(&new, std::fs::Permissions::from_mode(mode)).unwrap();
    std::fs::rename(&new, path).unwrap();
}

pub fn link(path: &Path) -> Option<String> {
    let target = std::fs::read_link(path).ok()?;
    Some(target.to_str()?.strip_prefix("versions/")?.to_string())
}

pub fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn file_sha256(path: &Path) -> String {
    sha256::hex(&sha256::digest(&std::fs::read(path).unwrap()))
}

/// A throwaway Ed25519 key in `dir`, made by ssh-keygen: its private key
/// file and its public key line (docs/update.md, "Signed manifests").
pub fn release_key(dir: &Path, name: &str) -> (PathBuf, String) {
    let key = dir.join(name);
    let made = Command::new("/usr/bin/ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", name, "-f"])
        .arg(&key)
        .output()
        .unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    let mut words = public.split_whitespace();
    let public = format!("{} {}", words.next().unwrap(), words.next().unwrap());
    (key, public)
}

/// The SHA-256 fingerprint of the throwaway key `key` (its private key
/// file, as `release_key` gives it), as `ssh-keygen -l` prints it:
/// `SHA256:<base64>`.
pub fn fingerprint(key: &Path) -> String {
    let out = Command::new("/usr/bin/ssh-keygen")
        .arg("-l")
        .arg("-f")
        .arg(key.with_extension("pub"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8(out.stdout).unwrap();
    let fingerprint = text.split_whitespace().nth(1).unwrap().to_string();
    assert!(fingerprint.starts_with("SHA256:"), "{text}");
    fingerprint
}

/// The SSHSIG of `data` by the private key `key`, in `namespace`.
pub fn signed(key: &Path, namespace: &str, data: &[u8]) -> String {
    let mut child = Command::new("/usr/bin/ssh-keygen")
        .args(["-q", "-Y", "sign", "-n", namespace, "-f"])
        .arg(key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// Serves `sig` beside `release`'s manifest on main.
pub fn serve_signature(setup: &Setup, release: &Release, sig: &str) {
    let target = format!("{API}/raw/release-hashes/releases/{}.json.sig?ref={MAIN}", release.tag());
    setup.forge.route(&target, ok(sig.as_bytes().to_vec()));
}

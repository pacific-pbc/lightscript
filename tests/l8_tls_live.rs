//! lsc/tls against real servers (docs/l8-tls.md, "Tests", "Live"): the
//! program tests/l8_tls_live/main.lsc, a package that imports lsc/tls,
//! lsc/tls_client and lsc/tls_roots as any caller does, calls
//! `tls_client.connect` with the system's roots and the time from `clock`,
//! then sends a minimal HTTP/1.1 GET over the `TlsStream` and reads the
//! response to its end, or reads imap.gmail.com's `* OK` greeting.
//!
//! It needs the network, so it is ignored by default:
//!
//!     cargo test --test l8_tls_live -- --ignored --nocapture
//!
//! It runs natively and on node (when `node` is on PATH), each host once
//! per run, eight at a time, and prints every line. Each host must give
//! what `HOSTS` expects: a whole exchange, the servers that take
//! secp256r1 but not X25519 among them (AWS's sqs, sts and sns,
//! my.1password.com), which the client's second key share reaches; for two servers
//! that hold an unknown User-Agent's request, the handshake.
//! Variables:
//!
//! 1. `LSC_TLS_LIVE_RUNS=native` or `node` runs one of the two;
//! 2. `LSC_TLS_LIVE_TAILNET=<the Mac's tailnet name>` adds `TAILNET_PORTS`
//!    on that name, which only the tailnet reaches; a value without a dot,
//!    such as the old `=1`, is refused;
//! 3. `LSC_TLS_LIVE_EXTRA=host:port:mode,...` adds hosts to the list, each
//!    expected to succeed (our own forge, for one, which the public copy
//!    doesn't name);
//! 4. `LSC_TLS_LIVE_HOSTS=host:port:mode,...` replaces the built-in list,
//!    each expected to succeed; 2 and 3 still add to it;
//! 5. `LSC_TLS_LIVE_LOG=path` appends each run's lines to `path`.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// What a host must give.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Expect {
    /// The handshake and the whole exchange.
    Ok,
    /// The handshake; the exchange may fail. www.amtrak.com and
    /// www.united.com (Akamai) hold a GET whose User-Agent they do not know
    /// with no answer: curl over OpenSSL with this test's User-Agent waits
    /// the same 20 s and gets nothing, and with its own gets 403 at once.
    Handshake,
}

/// The built-in list holds the public hosts: the brief's four
/// (www.google.com, github.com, api.anthropic.com, imap.gmail.com:993),
/// then each public host of the survey of public hosts (docs/l8-tls.md, "Tests",
/// "Live") that answers TLS 1.3: the hosts that LightScript programs
/// reach, then those that other programs and tooling reach, then a sample
/// of event-site hosts. The Mac's tailnet ports come only through
/// `LSC_TLS_LIVE_TAILNET` (`TAILNET_PORTS`), and our forge only through
/// `LSC_TLS_LIVE_EXTRA`.
const HOSTS: &[(&str, Expect)] = &[
    ("www.google.com:443:http", Expect::Ok),
    ("github.com:443:http", Expect::Ok),
    ("api.anthropic.com:443:http", Expect::Ok),
    ("imap.gmail.com:993:imap", Expect::Ok),
    ("openrouter.ai:443:http", Expect::Ok),
    ("api.openai.com:443:http", Expect::Ok),
    ("api.notion.com:443:http", Expect::Ok),
    ("api.buildkite.com:443:http", Expect::Ok),
    ("api.github.com:443:http", Expect::Ok),
    ("api.increase.com:443:http", Expect::Ok),
    ("storage.googleapis.com:443:http", Expect::Ok),
    ("cloudquotas.googleapis.com:443:http", Expect::Ok),
    ("us-central1-aiplatform.googleapis.com:443:http", Expect::Ok),
    ("gcp-us-central1.turbopuffer.com:443:http", Expect::Ok),
    ("api.turbopuffer.com:443:http", Expect::Ok),
    ("ntfy.sh:443:http", Expect::Ok),
    ("checkip.amazonaws.com:443:http", Expect::Ok),
    ("api.tailscale.com:443:http", Expect::Ok),
    ("api.typesafe.ai:443:http", Expect::Ok),
    ("api.duffel.com:443:http", Expect::Ok),
    ("readygo.build:443:http", Expect::Ok),
    ("www.readygo.build:443:http", Expect::Ok),
    ("www.googleapis.com:443:http", Expect::Ok),
    ("oauth2.googleapis.com:443:http", Expect::Ok),
    ("gmail.googleapis.com:443:http", Expect::Ok),
    ("accounts.google.com:443:http", Expect::Ok),
    ("meet.googleapis.com:443:http", Expect::Ok),
    ("admin.googleapis.com:443:http", Expect::Ok),
    ("pubsub.googleapis.com:443:http", Expect::Ok),
    ("api.fireworks.ai:443:http", Expect::Ok),
    ("bedrock-runtime.us-east-1.amazonaws.com:443:http", Expect::Ok),
    ("dashboard.increase.com:443:http", Expect::Ok),
    ("sandbox.increase.com:443:http", Expect::Ok),
    ("app.duffel.com:443:http", Expect::Ok),
    ("api.parse.bot:443:http", Expect::Ok),
    ("app.ticketmaster.com:443:http", Expect::Ok),
    ("us-east-2.oauth.signin.aws:443:http", Expect::Ok),
    ("www.linkedin.com:443:http", Expect::Ok),
    ("www.figma.com:443:http", Expect::Ok),
    ("bcr.bazel.build:443:http", Expect::Ok),
    ("pypi.org:443:http", Expect::Ok),
    ("files.pythonhosted.org:443:http", Expect::Ok),
    ("download.pytorch.org:443:http", Expect::Ok),
    ("huggingface.co:443:http", Expect::Ok),
    ("raw.githubusercontent.com:443:http", Expect::Ok),
    ("objects.githubusercontent.com:443:http", Expect::Ok),
    ("codeload.github.com:443:http", Expect::Ok),
    ("sh.rustup.rs:443:http", Expect::Ok),
    ("static.rust-lang.org:443:http", Expect::Ok),
    ("www.sqlite.org:443:http", Expect::Ok),
    ("ra.co:443:http", Expect::Ok),
    ("dice.fm:443:http", Expect::Ok),
    ("www.eventbrite.com:443:http", Expect::Ok),
    ("19hz.info:443:http", Expect::Ok),
    ("publicsf.com:443:http", Expect::Ok),
    ("resy.com:443:http", Expect::Ok),
    ("www.scarrspizza.com:443:http", Expect::Ok),
    ("www.amtrak.com:443:http", Expect::Handshake),
    ("www.united.com:443:http", Expect::Handshake),
    ("www.thechapelsf.com:443:http", Expect::Ok),
    ("sqs.us-east-2.amazonaws.com:443:http", Expect::Ok),
    ("sts.us-east-2.amazonaws.com:443:http", Expect::Ok),
    ("sns.us-west-2.amazonaws.com:443:http", Expect::Ok),
    ("my.1password.com:443:http", Expect::Ok),
];

/// The ports of the Mac that only its tailnet reaches, on the name that
/// `LSC_TLS_LIVE_TAILNET` gives.
const TAILNET_PORTS: &[u16] = &[443, 8443, 8445];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn succeeded(output: Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{stdout}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
}

/// The program's package in a scratch directory: main.lsc, and a
/// manifest that depends on lib/tls, lib/tls_client and lib/tls_roots,
/// granting each its capabilities.
fn program() -> PathBuf {
    let directory = root().join("target").join("l8-tls-live").join(std::process::id().to_string());
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::copy(root().join("tests/l8_tls_live/main.lsc"), directory.join("main.lsc")).unwrap();
    let lib = root().join("lib");
    std::fs::write(
        directory.join("package.lsc"),
        format!(
            "Package(\n  name: \"lsc/tls_live_test\"\n  version: \"0.1.0\"\n  capabilities: [log, net, random, clock, fs.read, env, args]\n  deps: [\n    Dep(name: \"tls\", path: \"{}\")\n    Dep(name: \"tls_client\", path: \"{}\", grant: [random, clock])\n    Dep(name: \"tls_roots\", path: \"{}\", grant: [fs.read, env])\n  ]\n)\n",
            lib.join("tls").display(),
            lib.join("tls_client").display(),
            lib.join("tls_roots").display()
        ),
    )
    .unwrap();
    succeeded(
        Command::new(lsc_test_compiler::path())
            .args(["pkg", "lock", "."])
            .current_dir(&directory)
            .output()
            .unwrap(),
    );
    directory
}

/// The hosts this run checks, with what each must give.
fn hosts() -> Vec<(String, Expect)> {
    let mut out: Vec<(String, Expect)> = match std::env::var("LSC_TLS_LIVE_HOSTS") {
        Ok(list) => list.split(',').filter(|h| !h.is_empty()).map(|h| (h.to_string(), Expect::Ok)).collect(),
        Err(_) => HOSTS.iter().map(|(h, e)| (h.to_string(), *e)).collect(),
    };
    if let Ok(host) = std::env::var("LSC_TLS_LIVE_TAILNET").map(|h| h.trim().to_string()) {
        assert!(
            host.contains('.'),
            "LSC_TLS_LIVE_TAILNET={host:?} is not a host name: \
             set LSC_TLS_LIVE_TAILNET=<the Mac's tailnet name>"
        );
        out.extend(TAILNET_PORTS.iter().map(|p| (format!("{host}:{p}:http"), Expect::Ok)));
    }
    if let Ok(list) = std::env::var("LSC_TLS_LIVE_EXTRA") {
        out.extend(list.split(',').filter(|h| !h.is_empty()).map(|h| (h.to_string(), Expect::Ok)));
    }
    out
}

/// Runs `command` (the program, then its arguments) on `hosts`, eight
/// processes at a time, and gives the roots line and each host's line, in
/// the order of `hosts`.
fn run_all(command: &[String], directory: &Path, hosts: &[(String, Expect)]) -> (String, Vec<String>) {
    let chunks: Vec<Vec<String>> = hosts
        .chunks(hosts.len().div_ceil(8).max(1))
        .map(|c| c.iter().map(|(h, _)| h.clone()).collect())
        .collect();
    let handles: Vec<_> = chunks
        .into_iter()
        .map(|chunk| {
            let command = command.to_vec();
            let directory = directory.to_path_buf();
            std::thread::spawn(move || {
                let output = Command::new(&command[0])
                    .args(&command[1..])
                    .args(&chunk)
                    .current_dir(&directory)
                    .output()
                    .unwrap();
                succeeded(output)
            })
        })
        .collect();
    let mut roots = String::new();
    let mut lines = Vec::new();
    for handle in handles {
        let output = handle.join().unwrap();
        for line in output.lines() {
            if line.starts_with("roots: ") {
                roots = line.to_string();
            } else {
                lines.push(line.to_string());
            }
        }
    }
    (roots, lines)
}

/// Checks each host's line against what it must give, prints them all,
/// and gives the lines that differ.
fn judge(run: &str, roots: &str, lines: &[String], hosts: &[(String, Expect)]) -> Vec<String> {
    let mut log = format!("== {run}: {roots}\n");
    let mut wrong = Vec::new();
    for (host, expect) in hosts {
        let label = host.rsplit_once(':').unwrap().0.to_string();
        let line = lines
            .iter()
            .find(|l| l.starts_with(&format!("{label} ")))
            .cloned()
            .unwrap_or_else(|| format!("{label} (no line)"));
        let good = match expect {
            Expect::Ok => line.starts_with(&format!("{label} ok ")),
            Expect::Handshake => {
                line.starts_with(&format!("{label} ok ")) || line.starts_with(&format!("{label} shaken "))
            }
        };
        log.push_str(&format!("{} {line}\n", if good { "  " } else { "X " }));
        if !good {
            wrong.push(format!("{run}: {line} (expected {expect:?})"));
        }
    }
    eprint!("{log}");
    if let Ok(path) = std::env::var("LSC_TLS_LIVE_LOG") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        file.write_all(log.as_bytes()).unwrap();
    }
    wrong
}

fn node_available() -> bool {
    Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success())
}

#[test]
#[ignore = "needs the network: cargo test --test l8_tls_live -- --ignored --nocapture"]
fn tls_connect_and_an_http_get_reach_real_servers() {
    let directory = program();
    let hosts = hosts();
    let runs = std::env::var("LSC_TLS_LIVE_RUNS").unwrap_or_else(|_| "native,node".to_string());
    let mut wrong = Vec::new();
    let mut ran = 0;
    if runs.split(',').any(|r| r == "native") {
        let binary = directory.join("live");
        succeeded(
            Command::new(lsc_test_compiler::path())
                .args(["build", "--dev", ".", "-o", binary.to_str().unwrap()])
                .current_dir(&directory)
                .output()
                .unwrap(),
        );
        let (roots, lines) = run_all(&[binary.to_str().unwrap().to_string()], &directory, &hosts);
        wrong.extend(judge("native", &roots, &lines, &hosts));
        ran += 1;
    }
    if runs.split(',').any(|r| r == "node") {
        if node_available() {
            let script = directory.join("live.mjs");
            succeeded(
                Command::new(lsc_test_compiler::path())
                    .args([
                        "build",
                        "--dev",
                        "--target",
                        "node",
                        "--main",
                        ".",
                        "-o",
                        script.to_str().unwrap(),
                    ])
                    .current_dir(&directory)
                    .output()
                    .unwrap(),
            );
            let command = ["node".to_string(), script.to_str().unwrap().to_string()];
            let (roots, lines) = run_all(&command, &directory, &hosts);
            wrong.extend(judge("node", &roots, &lines, &hosts));
            ran += 1;
        } else {
            eprintln!("skipping the node run: `node` is not on PATH");
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert!(ran > 0, "LSC_TLS_LIVE_RUNS named no run: {runs}");
    assert!(wrong.is_empty(), "hosts that did not give what they must:\n{}", wrong.join("\n"));
}

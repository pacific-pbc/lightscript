//! Catalog CLI (docs/c0-catalog.md, "CLI"): lib/catalog_server's `cliLine`
//! turns one argv into one `tools/call` line. A small host for the shop
//! example (tests/catalog/shop) runs that line through `begin`,
//! `dispatch` and `finishCall`, as its stdio loop would, and prints the
//! response; `--show` prints the line instead of running it.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(out: &Output) -> String {
    format!(
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn ok(out: Output) -> Output {
    assert!(out.status.success(), "{}", text(&out));
    out
}

const CAPS: &str = "stdio, args, fs.write, net, log.stderr, random, clock";

const CLI_HOST: &str = r#"import lsc/catalog_server.{Call, CallResult, CliUsage, Namespace, Server, begin, buildCatalog, cliLine, drawKey, finishCall, respond}
import dispatch

scopes:
  Scope("orders:read", class: read)
  Scope("orders:write", class: write)
  Scope("customers:read", class: sensitive)

fn main[stdio, args, fs.write, net, log.stderr, random, clock]() -> null | IoError:
  ops = dispatch.ops()
  server = Server(
    name: "shop"
    version: "0.1.0"
    instructions: "Read the catalog tool first."
    example_path: "orders.count"
    read_title: "Call a read operation"
    read_description: "Run an operation whose effects are read."
    sensitive_title: "Call a sensitive operation"
    sensitive_description: "Run an operation whose effects are sensitive."
    catalog: buildCatalog("1.0.0", Namespace(path: "", summary: "The shop.", when: "Read it first.", why: "It lists the operations.", how: "Read a namespace."), [], ops)
    ops: ops
    key: drawKey().await!
  )
  let argv = args.list()
  let show = false
  if (argv.get(0) ?: "") == "--show":
    now show = true
    mut rest: List<str> = []
    let i = 1
    while i < argv.length():
      now rest.push(argv.get(i) ?: "")
      now i = i.add(1, saturate)
    now argv = rest
  line = cliLine(ops, argv, 1)
  if line is CliUsage:
    await respond(line.message)!
    if line.asked: return null
    return OtherIoError(message: "usage")
  if show:
    await respond(line)!
    return null
  step <= begin(server, line, line.length(), clock.nowMs())
  let out = step.line
  call = step.call
  if call is Call:
    result <= dispatch.dispatch(server, call, "")
    now out <= finishCall(server, call, result)
  await respond(out)!
  null
"#;

/// The shop's dispatch, generated into a scratch host package with the CLI
/// host as its main module; built once per test.
fn host(name: &str) -> PathBuf {
    let data = root().join("tests/catalog/shop");
    let host = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("catalog_cli").join(name);
    let _ = std::fs::remove_dir_all(&host);
    std::fs::create_dir_all(host.join("orders")).unwrap();
    ok(lsc()
        .arg("catalog")
        .arg("--serve")
        .arg(host.join("dispatch"))
        .arg("--data")
        .arg(&data)
        .output()
        .unwrap());
    std::fs::copy(data.join("orders/orders.lsc"), host.join("orders/orders.lsc")).unwrap();
    std::fs::copy(data.join("catalog-read-overrides.toml"), host.join("catalog-read-overrides.toml"))
        .unwrap();
    std::fs::write(host.join("main.lsc"), CLI_HOST).unwrap();
    std::fs::write(
        host.join("package.lsc"),
        format!("Package(\n  name: \"lsc/shop_cli\"\n  version: \"0.1.0\"\n  capabilities: [{CAPS}]\n  deps: []\n)\n"),
    )
    .unwrap();
    ok(lsc().args(["pkg", "lock", "."]).current_dir(&host).output().unwrap());
    let bin = host.join("shop-cli");
    ok(lsc().arg("build").arg(&host).arg("-o").arg(&bin).output().unwrap());
    bin
}

fn run(bin: &Path, argv: &[&str]) -> Output {
    Command::new(bin).args(argv).output().unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn has(out: &str, part: &str) {
    assert!(out.contains(part), "missing {part}\n{out}");
}

#[test]
fn the_cli_lines_name_the_right_tool_and_args() {
    let bin = host("lines");
    let line = stdout(&ok(run(&bin, &["--show", "orders.rate", "--sku", "abcd"])));
    has(&line, r#""method":"tools/call""#);
    has(&line, r#""name":"call_read""#);
    has(&line, r#""arguments":{"path":"orders.rate","args":{"sku":"abcd"}}"#);
    // A string field takes a number-like value as text.
    let line = stdout(&ok(run(&bin, &["--show", "orders.rate", "--sku", "2026"])));
    has(&line, r#""args":{"sku":"2026"}"#);
    has(&line, r#""io.modelcontextprotocol/protocolVersion":"2026-07-28""#);

    // A JSON value is sent as JSON; `--field=value` works too.
    let line = stdout(&ok(run(&bin, &["--show", "orders.address", "--id=7"])));
    has(&line, r#""name":"call_sensitive""#);
    has(&line, r#""args":{"id":7}"#);

    // `--json` adds an object's members, next to flags.
    let line = stdout(&ok(run(
        &bin,
        &[
            "--show",
            "orders.create",
            "--json",
            r#"{"lines":[],"stage":"Pending"}"#,
            "--idempotency_key",
            "k1",
        ],
    )));
    has(&line, r#""name":"call_write""#);
    has(&line, r#""args":{"lines":[],"stage":"Pending","idempotency_key":"k1"}"#);

    let line = stdout(&ok(run(&bin, &["--show", "list", "orders"])));
    has(&line, r#""name":"catalog""#);
    has(&line, r#""arguments":{"path":"orders","budget":20000}"#);
}

#[test]
fn an_optional_text_field_takes_null_as_null() {
    let bin = host("null");
    // orders.count's `cursor` is `string?`: the bare word null is JSON null.
    let line = stdout(&ok(run(&bin, &["--show", "orders.count", "--cursor", "null"])));
    has(&line, r#""args":{"cursor":null}"#);
    // Any other value stays text, as for a `string` field.
    let line = stdout(&ok(run(&bin, &["--show", "orders.count", "--cursor", "7"])));
    has(&line, r#""args":{"cursor":"7"}"#);
    // A `string` field still sends the word null as text.
    let line = stdout(&ok(run(&bin, &["--show", "orders.rate", "--sku", "null"])));
    has(&line, r#""args":{"sku":"null"}"#);
    // A `string?` field gets the text "null" through --json, as the docs say.
    let line = stdout(&ok(run(&bin, &["--show", "orders.count", "--json", r#"{"cursor":"null"}"#])));
    has(&line, r#""args":{"cursor":"null"}"#);
}

#[test]
fn the_cli_runs_reads_and_writes() {
    let bin = host("runs");
    let out = stdout(&ok(run(&bin, &["orders.rate", "--sku", "abcd"])));
    has(&out, r#""isError":false"#);
    has(&out, r#""result":4"#);

    let out = stdout(&ok(run(
        &bin,
        &[
            "orders.create",
            "--lines",
            r#"[{"sku":"a","quantity":2,"gift":false}]"#,
            "--stage",
            "Pending",
            "--idempotency_key",
            "k1",
        ],
    )));
    has(&out, r#""result":1"#);

    // A typed problem comes back as the server writes it.
    let out = stdout(&ok(run(&bin, &["orders.rate"])));
    has(&out, r#""isError":true"#);
    has(&out, r#""code":"missing_field""#);

    let out = stdout(&ok(run(&bin, &["list"])));
    has(&out, "orders.create");
}

#[test]
fn a_wrong_argv_gives_the_usage() {
    let bin = host("usage");
    let out = run(&bin, &["help"]);
    assert!(out.status.success(), "{}", text(&out));
    has(&stdout(&out), "orders.create");

    let out = run(&bin, &["orders.rat"]);
    assert!(!out.status.success(), "{}", text(&out));
    has(&stdout(&out), "unknown operation `orders.rat`. Did you mean `orders.rate`?");

    for (argv, part) in [
        (vec!["orders.rate", "sku"], "expected a --field flag, got `sku`"),
        (vec!["orders.rate", "--sku"], "--sku needs a value"),
        (vec!["orders.create", "--stage", "--lines", "[]"], "--stage needs a value"),
        (vec!["orders.rate", "--sku", "a", "--sku=b"], "`sku` is given twice"),
        (
            vec!["orders.create", "--stage", "Pending", "--json", r#"{"stage":"Shipped"}"#],
            "`stage` is given twice",
        ),
        (
            vec!["orders.create", "--json", r#"{"stage":"Shipped"}"#, "--stage", "Pending"],
            "`stage` is given twice",
        ),
        (vec!["orders.rate", "--json", "[1]"], "--json must be a JSON object"),
        (vec!["orders.rate", "--json", "{"], "--json is not valid JSON"),
    ] {
        let out = run(&bin, &argv);
        assert!(!out.status.success(), "{argv:?}: {}", text(&out));
        has(&stdout(&out), part);
    }
}

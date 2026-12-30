//! `lsc fix --flag-catch` (compiler/lsc/fix_flag_catch.lsc): the opt-in
//! repair of a `catch` after one of lsc/flags' getters.
//!
//! A `getX("n") catch d` reads the flag's value where the chosen command's
//! scope declares `n` as that kind, and `d` anywhere else; one
//! `flags.values` call into a struct whose fields default to the catches
//! reads the same. These tests run the program before and after the repair
//! on a command line for each way a read can go:
//!
//! 1. the flag is not in the chosen command's scope (`plain`, and the
//!    program with no command);
//! 2. it is declared and not given (its declared default, not the catch's);
//! 3. it is given;
//! 4. it is declared as another kind in another command (a kind mismatch):
//!    the site is left as written, and the whole function still reads as it
//!    did.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_LOG", "off")
        .env("LSC_FLAG_CATCH", "off")
        .output()
        .unwrap()
}

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("fix_flag_catch")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Both of the run's streams, as one text.
fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

/// What the tool prints for `argv`, and its exit code.
fn ran(dir: &Path, argv: &[&str]) -> (Option<i32>, String) {
    let mut args = vec!["run", "tool.lsc", "--"];
    args.extend_from_slice(argv);
    let out = lsc(dir, &args);
    (out.status.code(), said(&out))
}

/// Each way a read can go: not in scope, declared and not given, given.
const ARGVS: &[&[&str]] = &[
    &[],
    &["plain"],
    &["serve"],
    &[
        "serve",
        "--port",
        "4000",
        "--name",
        "given",
        "--no-live",
        "--peer",
        "a",
        "--peer",
        "b",
        "--call-exit",
        "7",
        "--repo",
        "r",
        "--max-messages",
        "3",
        "--apply",
        "--resident",
        "acct",
    ],
    &["serve", "--port=1", "--live", "--max-messages", "0"],
    &["mismatch"],
];

/// The program: `serve` declares what `settings` reads; `plain` and the
/// program itself declare none of it; `mismatch` declares `size` as an int
/// and `serve` as a string.
const TOOL: &str = r#"import lsc/flags

struct Cfg:
  out: str
  batch: int

const fallback_title = "const-default"

fn cli() -> flags.Command:
  flags.command("tool", "a tool").flag(
    flags.boolFlag("verbose", false, "verbose")
  ).subcommand(
    flags.command("serve", "serve").flag(
      flags.intFlag("port", 9000, "port")
    ).flag(
      flags.stringFlag("name", "declared", "name")
    ).flag(
      flags.boolFlag("live", true, "live")
    ).flag(
      flags.listFlag("peer", "peers")
    ).flag(
      flags.intFlag("call-exit", -5, "exit")
    ).flag(
      flags.stringFlag("repo", "dot", "repo")
    ).flag(
      flags.intFlag("max-messages", 11, "messages")
    ).flag(
      flags.boolFlag("apply", false, "apply")
    ).flag(
      flags.boolFlag("resident", false, "resident")
    ).flag(
      flags.stringFlag("title", "declared-title", "title")
    ).flag(
      flags.stringFlag("size", "big", "size")
    ).arg(flags.optionalArg("account", "declared-all", "account"))
  ).subcommand(
    flags.command("plain", "plain")
  ).subcommand(
    flags.command("mismatch", "mismatch").flag(
      flags.intFlag("size", 4, "size")
    )
  )

fn join(a: str, b: str, c: str) -> str:
  a + "|" + b + "|" + c

fn settings(read: flags.Parsed) -> str | flags.FlagError:
  port = read.getInt("port") catch 8787
  name = read.getString("name") catch "fallback"
  live = read.getBool("live") catch false
  peers = read.getList("peer") catch []
  call_exit = read.getInt("call-exit") catch -1
  repo = join(name, "x", read.getString("repo") catch ".")
  cfg = Cfg(out: read.getString("repo") catch ".", batch: read.getInt("port") catch 8787)
  personal = (read.getString("account") catch "all") != "personal"
  some = (read.getInt("max-messages") catch 0) != 0
  idle = not (read.getBool("apply") catch false)
  both = read.command == "serve" and (read.getBool("apply") catch false)
  text = f'port=${port} name=${name} live=${live} peers=${peers.length()} exit=${call_exit}'
  more = f'repo=${repo} cfg=${cfg.out}/${cfg.batch} personal=${personal} some=${some} idle=${idle} both=${both}'
  if read.getBool("resident") catch false:
    return text + " resident " + more
  text + " " + more

fn rootOf(read: flags.Parsed) -> str | flags.FlagError:
  read.getString("repo") catch "."

fn wrap(s: str) -> str:
  "[" + s + "]"

fn plus(a: str, b: str, c: str, d: List<str>) -> str:
  a + b + c + d.join(",")

fn shapes(p: flags.Parsed) -> str | flags.FlagError:
  plus(
    p.getString("account") catch "all",
    wrap(p.getString("repo") catch ""),
    p.getString("title") catch "t",
    p.getList("peer") catch [],
  )

fn kept(read: flags.Parsed) -> str | flags.FlagError:
  size = read.getInt("size") catch 3
  most = read.getInt("max-messages") catch 9
  title = read.getString("title") catch fallback_title
  belief = read.optString("name") catch null
  f'size=${size} most=${most} title=${title} belief=${belief ?: "none"}'

fn main[args, log]() -> int in 0..255:
  parsed = flags.parse(cli(), args.list())
  if parsed is flags.Help:
    return 2
  if parsed is flags.FlagError:
    log.error(parsed.message)
    return 2
  log(settings(parsed) catch "misread")
  log(rootOf(parsed) catch "misread")
  log(shapes(parsed) catch "misread")
  log(kept(parsed) catch "misread")
  0
"#;

fn tool_dir(name: &str) -> PathBuf {
    let dir = workspace(name);
    std::fs::write(dir.join("tool.lsc"), TOOL).unwrap();
    dir
}

/// What every command line prints, with its exit code.
fn outputs(dir: &Path) -> Vec<(Option<i32>, String)> {
    ARGVS.iter().map(|argv| ran(dir, argv)).collect()
}

#[test]
fn check_notes_each_site_writes_nothing_and_exits_3() {
    let dir = tool_dir("check");
    let out = lsc(&dir, &["fix", "--flag-catch", "--check", "tool.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(3), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("tool.lsc")).unwrap(), TOOL, "{text}");
    assert!(text.contains("lsc fix --flag-catch: 19 would be rewritten, 3 left"), "{text}");
}

#[test]
fn the_repair_reads_the_same_value_on_every_path() {
    let dir = tool_dir("same");
    let before = outputs(&dir);
    for (code, text) in &before {
        assert_eq!(*code, Some(0), "{text}");
    }
    let out = lsc(&dir, &["fix", "--flag-catch", "tool.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("lsc fix --flag-catch: 19 rewritten, 3 left"), "{text}");
    let after = std::fs::read_to_string(dir.join("tool.lsc")).unwrap();
    // The values struct, in read order, with the catches' defaults.
    assert!(
        after.contains(
            "struct SettingsGiven:\n  port: int = 8787\n  name: str = \"fallback\"\n  live: bool = false\n  peer: List<str> = []\n"
        ),
        "{after}"
    );
    assert!(after.contains("  call_exit: int = -1\n  repo: str = \".\"\n"), "{after}");
    assert!(after.contains("struct RootOfGiven:\n  repo: str = \".\"\n"), "{after}");
    assert!(after.contains("  given = flags.values(read, json.codec<SettingsGiven>())!\n"), "{after}");
    assert!(after.contains("import lsc/json\n"), "{after}");
    // Parentheses that only grouped a site go with it; a call's stay.
    assert!(after.contains("personal = given.account != \"personal\""), "{after}");
    assert!(after.contains("some = given.max_messages != 0"), "{after}");
    assert!(after.contains("idle = not given.apply"), "{after}");
    assert!(after.contains("and given.apply\n"), "{after}");
    assert!(after.contains("wrap(given.repo)"), "{after}");
    assert!(!after.contains("(given.account)") && !after.contains("not (given"), "{after}");
    assert!(after.contains("if given.resident:"), "{after}");
    assert!(after.contains("join(name, \"x\", given.repo)"), "{after}");
    // A site that ends a call's line, in a call whose arguments are on lines of their own.
    assert!(
        after.contains("    given.account,\n    wrap(given.repo),\n    given.title,\n    given.peer,\n"),
        "{after}"
    );
    assert!(after.contains("struct ShapesGiven:\n  account: str = \"all\"\n  repo: str = \"\"\n  title: str = \"t\"\n  peer: List<str> = []\n"), "{after}");
    // `size` is declared as a string in `serve` and an int in `mismatch`: its read
    // stays, since a `values` field of the wrong kind in `serve` would make the
    // struct give no value at all, and `most` would read 9, not the declared 11.
    assert!(after.contains("struct KeptGiven:\n  max_messages: int = 9\n"), "{after}");
    // The sites that stay.
    assert!(after.contains("read.getInt(\"size\") catch 3"), "{after}");
    assert!(after.contains("read.getString(\"title\") catch fallback_title"), "{after}");
    assert!(after.contains("read.optString(\"name\") catch null"), "{after}");
    assert_eq!(outputs(&dir), before, "the program reads what it read before\n{after}");
    // A second run finds nothing to write.
    let again = lsc(&dir, &["fix", "--flag-catch", "--check", "tool.lsc"]);
    assert_eq!(again.status.code(), Some(0), "{}", said(&again));
    assert!(said(&again).contains("0 would be rewritten, 3 left"), "{}", said(&again));
}

#[test]
fn each_site_left_says_why() {
    let dir = tool_dir("left");
    let out = lsc(&dir, &["fix", "--flag-catch", "--check", "tool.lsc"]);
    let text = said(&out);
    // A kind mismatch names the declaration that differs.
    assert!(
        text.contains("`getInt(\"size\") catch ...` left: `size` is declared as str at tool.lsc:"),
        "{text}"
    );
    // A constant is not a literal.
    assert!(
        text.contains("`getString(\"title\") catch ...` left: the default is the constant `fallback_title`"),
        "{text}"
    );
    // No `values` field reads null.
    assert!(text.contains("`optString(\"name\") catch ...` left: `optString` reads null"), "{text}");
}

#[test]
fn a_declaration_with_a_name_that_is_not_a_literal_stops_the_proof() {
    let dir = workspace("dynamic");
    let program = "import lsc/flags\n\nfn declared(name: str) -> flags.Flag:\n  flags.intFlag(name, 1, \"n\")\n\nfn cli() -> flags.Command:\n  flags.command(\"t\", \"t\").flag(declared(\"port\"))\n\nfn port(read: flags.Parsed) -> int:\n  read.getInt(\"port\") catch 1\n\nfn main[args]() -> int in 0..255:\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Parsed:\n    return if port(parsed) == 1: 0 else: 1\n  2\n";
    std::fs::write(dir.join("tool.lsc"), program).unwrap();
    let out = lsc(&dir, &["fix", "--flag-catch", "tool.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(
        text.contains("a declaration whose name is not a literal (at tool.lsc:4) makes the proof impossible"),
        "{text}"
    );
    assert!(text.contains("lsc fix --flag-catch: 0 rewritten, 1 left"), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("tool.lsc")).unwrap(), program);
}

#[test]
fn a_name_no_declaration_gives_and_a_second_receiver_are_left() {
    let dir = workspace("others");
    let program = "import lsc/flags\n\nfn cli() -> flags.Command:\n  flags.command(\"t\", \"t\").flag(flags.intFlag(\"port\", 1, \"p\"))\n\nfn two(a: flags.Parsed, b: flags.Parsed) -> int | flags.FlagError:\n  x = a.getInt(\"port\") catch 1\n  y = b.getInt(\"port\") catch 2\n  z = a.getInt(\"ghost\") catch 3\n  x.add(y, saturate).add(z, saturate)\n\nfn main[args]() -> int in 0..255:\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Parsed:\n    return if (two(parsed, parsed) catch 0) == 5: 0 else: 1\n  2\n";
    std::fs::write(dir.join("tool.lsc"), program).unwrap();
    // The program does not run (`ghost` is declared nowhere), but `lsc fix`
    // checks it as a library, whose reads another program may declare.
    let out = lsc(&dir, &["fix", "--flag-catch", "tool.lsc"]);
    let text = said(&out);
    assert!(text.contains("left: no declaration of `ghost` in the program"), "{text}");
    assert!(text.contains("left: its receiver `b` is not the `a` the other sites"), "{text}");
    assert!(text.contains("lsc fix --flag-catch: 1 rewritten, 2 left"), "{text}");
    let after = std::fs::read_to_string(dir.join("tool.lsc")).unwrap();
    assert!(
        after.contains("  y = b.getInt(\"port\") catch 2\n  z = a.getInt(\"ghost\") catch 3\n"),
        "{after}"
    );
    assert!(after.contains("  x = given.port\n"), "{after}");
}

#[test]
fn a_flag_built_by_hand_stops_every_rewrite() {
    let dir = workspace("by-hand");
    let program = "import lsc/flags\n\nfn extra() -> flags.Flag:\n  base = flags.intFlag(\"size\", 1, \"s\")\n  flags.Flag(...base, name: \"port\")\n\nfn cli() -> flags.Command:\n  flags.command(\"t\", \"t\").flag(extra()).flag(flags.boolFlag(\"live\", false, \"l\"))\n\nfn reads(read: flags.Parsed) -> int:\n  live = read.getBool(\"live\") catch true\n  port = read.getInt(\"port\") catch 1\n  name = read.optString(\"name\") catch null\n  if live and name == null: port else: 0\n\nfn main[args]() -> int in 0..255:\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Parsed:\n    return if reads(parsed) == 1: 0 else: 1\n  2\n";
    std::fs::write(dir.join("tool.lsc"), program).unwrap();
    let out = lsc(&dir, &["fix", "--flag-catch", "tool.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    // Each site is left, with where the declaration is built.
    assert!(text.matches("by hand at tool.lsc:5").count() == 3, "{text}");
    assert!(text.contains("lsc fix --flag-catch: 0 rewritten, 3 left"), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("tool.lsc")).unwrap(), program);
}

#[test]
fn a_name_read_with_two_defaults_is_left_and_the_others_are_written() {
    let dir = workspace("mixed");
    let program = "import lsc/flags as fl\n\nfn cli() -> fl.Command:\n  fl.command(\"t\", \"t\").flag(fl.intFlag(\"port\", 7, \"p\")).flag(fl.intFlag(\"max-messages\", 8, \"m\"))\n\nfn mixed(read: fl.Parsed) -> int | fl.FlagError:\n  a = read.getInt(\"port\") catch 1\n  b = read.getInt(\"port\") catch 2\n  c = read.getInt(\"max-messages\") catch 3\n  a.add(b, saturate).add(c, saturate)\n\nfn main[args]() -> int in 0..255:\n  parsed = fl.parse(cli(), args.list())\n  if parsed is fl.Parsed:\n    return if (mixed(parsed) catch 0) == 22: 0 else: 1\n  2\n";
    std::fs::write(dir.join("tool.lsc"), program).unwrap();
    let before = ran(&dir, &[]);
    assert_eq!(before.0, Some(0), "{}", before.1);
    let out = lsc(&dir, &["fix", "--flag-catch", "tool.lsc"]);
    let text = said(&out);
    assert!(
        text.contains(
            "`getInt(\"port\") catch ...` left: `port` is read with different defaults in this function"
        ),
        "{text}"
    );
    assert!(text.contains("lsc fix --flag-catch: 1 rewritten, 2 left"), "{text}");
    let after = std::fs::read_to_string(dir.join("tool.lsc")).unwrap();
    // The file's own names for the libraries are used, and lsc/json is added.
    assert!(after.contains("given = fl.values(read, json.codec<MixedGiven>())!"), "{after}");
    assert!(after.contains("import lsc/json\n"), "{after}");
    assert!(after.contains("struct MixedGiven:\n  max_messages: int = 3\n"), "{after}");
    assert_eq!(ran(&dir, &[]), before, "{after}");
}

#[test]
fn names_that_read_into_one_field_stop_every_rewrite() {
    let dir = workspace("collision");
    let program = "import lsc/flags\n\nfn cli() -> flags.Command:\n  flags.command(\"t\", \"t\").flag(flags.intFlag(\"a-b\", 7, \"p\")).flag(flags.intFlag(\"a_b\", 8, \"m\")).flag(flags.intFlag(\"c\", 9, \"c\"))\n\nfn one(read: flags.Parsed) -> int:\n  read.getInt(\"c\") catch 1\n\nfn main[args]() -> int in 0..255:\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Parsed:\n    return if one(parsed) == 9: 0 else: 1\n  2\n";
    std::fs::write(dir.join("tool.lsc"), program).unwrap();
    let out = lsc(&dir, &["fix", "--flag-catch", "tool.lsc"]);
    let text = said(&out);
    assert!(text.contains("`a-b` and `a_b` read into one field, `a_b`"), "{text}");
    assert!(text.contains("lsc fix --flag-catch: 0 rewritten, 1 left"), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("tool.lsc")).unwrap(), program);
}

#[test]
fn it_does_not_mix_with_the_other_fix_modes() {
    let dir = tool_dir("mix");
    for other in ["--prod", "--fmt", "--fluent"] {
        let out = lsc(&dir, &["fix", "--flag-catch", other, "tool.lsc"]);
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        assert!(said(&out).contains("`--flag-catch` makes only the flag-catch repair"), "{}", said(&out));
    }
    // The modes that refuse a mix name `--flag-catch` among what they refuse.
    let refusals = [
        (
            "--saturate",
            "lsc fix: `--saturate` makes only the saturate rewrites and does not mix with `--prod`, `--fmt`, `--fluent`, `--flag-catch`, `--docstrings` or `--str`: run `lsc fix` with those apart",
        ),
        (
            "--errors-only",
            "lsc fix: `--errors-only` makes only the edits the errors ask for and does not mix with `--prod`, `--fmt`, `--fluent`, `--flag-catch`, `--docstrings`, `--str` or `--saturate`: run `lsc fix` with those apart",
        ),
        (
            "--docstrings",
            "lsc fix: `--docstrings` makes only the docstrings rewrite and does not mix with `--prod`, `--fmt`, `--fluent`, `--flag-catch` or `--str`: run `lsc fix` with those apart",
        ),
        (
            "--str",
            "lsc fix: `--str` makes only the `string-is-str` rewrite and does not mix with `--fluent`, `--flag-catch`, `--prod`, `--fmt`: run `lsc fix` with those apart",
        ),
    ];
    for (mode, message) in refusals {
        let out = lsc(&dir, &["fix", mode, "--flag-catch", "tool.lsc"]);
        assert_eq!(out.status.code(), Some(1), "{mode}: {}", said(&out));
        assert!(said(&out).contains(message), "{mode}: {}", said(&out));
        assert_eq!(std::fs::read_to_string(dir.join("tool.lsc")).unwrap(), TOOL);
    }
}

/// The flags the leave cases read: `port` an int, the others strings.
const LEAVE_FLAGS: &str = "fn cli() -> flags.Command:\n  flags.command(\"t\", \"t\").flag(flags.intFlag(\"port\", 7, \"p\")).flag(flags.stringFlag(\"type\", \"\", \"t\")).flag(flags.stringFlag(\"in\", \"\", \"i\")).flag(flags.stringFlag(\"Big\", \"\", \"b\")).flag(flags.stringFlag(\"name\", \"\", \"n\"))\n\n";

/// A program whose function `f` holds the case, with `call` as what `main` runs.
fn leave_program(imports: &str, before_f: &str, f: &str, call: &str) -> String {
    format!(
        "import lsc/flags\n{imports}\n{LEAVE_FLAGS}{before_f}{f}\nfn main[args]() -> int in 0..255:\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Parsed:\n    return if {call} == 7: 0 else: 1\n  2\n"
    )
}

/// `lsc fix --flag-catch` on `program`: nothing is rewritten, the file is as
/// written, and the notes hold `why`.
fn left_whole(name: &str, program: &str, why: &str) {
    let dir = workspace(name);
    std::fs::write(dir.join("tool.lsc"), program).unwrap();
    let out = lsc(&dir, &["fix", "--flag-catch", "tool.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{name}: {text}");
    assert!(text.contains(why), "{name}: {text}");
    assert!(text.contains("lsc fix --flag-catch: 0 rewritten, 1 left"), "{name}: {text}");
    assert_eq!(std::fs::read_to_string(dir.join("tool.lsc")).unwrap(), program, "{name}");
}

#[test]
fn a_rewrite_that_does_not_check_is_left_and_says_so() {
    // A local named `json` meets the import the rewrite adds.
    let f =
        "fn f(read: flags.Parsed) -> int | flags.FlagError:\n  json = 3\n  read.getInt(\"port\") catch 7\n";
    left_whole(
        "recheck",
        &leave_program("", "", f, "(f(parsed) catch 0)"),
        "left: does not check once rewritten",
    );
}

#[test]
fn a_receiver_rebound_after_its_first_site_is_left() {
    let f = "fn f(a: flags.Parsed, b: flags.Parsed) -> int:\n  let r = a\n  x = r.getInt(\"port\") catch 7\n  now r = b\n  x.add(r.getInt(\"port\") catch 7, saturate)\n";
    let dir = workspace("rebound");
    let program = leave_program("", "", f, "f(parsed, parsed)").replace("== 7", "== 14");
    std::fs::write(dir.join("tool.lsc"), &program).unwrap();
    let out = lsc(&dir, &["fix", "--flag-catch", "tool.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(
        text.matches("the receiver `r` is not a parameter or a plain local of the body that is bound once")
            .count()
            == 2,
        "{text}"
    );
    assert!(text.contains("lsc fix --flag-catch: 0 rewritten, 2 left"), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("tool.lsc")).unwrap(), program);
}

#[test]
fn a_reserved_word_and_a_name_that_is_not_snake_case_are_left() {
    let word = "fn f(read: flags.Parsed) -> int:\n  (read.getString(\"in\") catch \"\").length()\n";
    left_whole(
        "reserved",
        &leave_program("", "", word, "f(parsed)"),
        "`in` is a reserved word, so no field of a struct has its name",
    );
    let big = "fn f(read: flags.Parsed) -> int:\n  (read.getString(\"Big\") catch \"\").length()\n";
    left_whole(
        "case",
        &leave_program("", "", big, "f(parsed)"),
        "`Big` does not make a snake_case field name",
    );
}

#[test]
fn a_keyword_a_field_takes_is_written_as_its_own_name() {
    // `type` is a keyword, and a field may still be named `type`: no `_value`.
    let dir = workspace("keyword");
    let f = "fn f(read: flags.Parsed) -> int | flags.FlagError:\n  7.add((read.getString(\"type\") catch \"\").length(), saturate)\n";
    std::fs::write(dir.join("tool.lsc"), leave_program("", "", f, "(f(parsed) catch 0)")).unwrap();
    let before = [ran(&dir, &[]), ran(&dir, &["--type", "ab"])];
    let out = lsc(&dir, &["fix", "--flag-catch", "tool.lsc"]);
    let text = said(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("lsc fix --flag-catch: 1 rewritten, 0 left"), "{text}");
    let after = std::fs::read_to_string(dir.join("tool.lsc")).unwrap();
    assert!(after.contains("  type: str = \"\"\n"), "{after}");
    assert!(after.contains("given.type"), "{after}");
    assert!(!after.contains("type_value"), "{after}");
    assert_eq!([ran(&dir, &[]), ran(&dir, &["--type", "ab"])], before, "{after}");
}

#[test]
fn a_return_type_through_an_alias_or_a_nested_union_is_rewritten() {
    // The FlagError may sit behind a type alias of the program's or inside a
    // nested union: the function can still pass it up with `!`.
    for (name, before_f, ret) in [
        ("alias", "type R = int | flags.FlagError\n\n", "R"),
        ("nested", "", "int | (flags.FlagError | IoError)"),
    ] {
        let dir = workspace(name);
        let f = format!("fn f(read: flags.Parsed) -> {ret}:\n  read.getInt(\"port\") catch 7\n");
        let program = leave_program("", before_f, &f, "(f(parsed) catch 0)");
        std::fs::write(dir.join("tool.lsc"), &program).unwrap();
        let before = [ran(&dir, &[]), ran(&dir, &["--port", "9"])];
        let out = lsc(&dir, &["fix", "--flag-catch", "tool.lsc"]);
        let text = said(&out);
        assert_eq!(out.status.code(), Some(0), "{name}: {text}");
        assert!(text.contains("lsc fix --flag-catch: 1 rewritten, 0 left"), "{name}: {text}");
        let after = std::fs::read_to_string(dir.join("tool.lsc")).unwrap();
        assert!(after.contains("given = flags.values(read, json.codec<FGiven>())!"), "{name}: {after}");
        assert_eq!([ran(&dir, &[]), ran(&dir, &["--port", "9"])], before, "{name}: {after}");
    }
}

#[test]
fn a_function_that_cannot_return_a_flag_error_is_left_whole() {
    // The binding the fix writes is `flags.values(...)!`, which passes a
    // FlagError up: a function whose return type holds none keeps its sites,
    // rather than a `catch` that gives every flag its default in silence.
    let f = "fn f(read: flags.Parsed) -> int:\n  read.getInt(\"port\") catch 3\n";
    left_whole(
        "no-flag-error",
        &leave_program("", "", f, "f(parsed)"),
        "the function can't return a FlagError, which the `flags.values(...)!` it would write passes up",
    );
    // Nor does an alias or a nested union that holds none.
    let alias = "fn f(read: flags.Parsed) -> R:\n  read.getInt(\"port\") catch 3\n";
    left_whole(
        "no-flag-error-alias",
        &leave_program("", "type R = int | IoError\n\n", alias, "(f(parsed) catch 0)"),
        "the function can't return a FlagError, which the `flags.values(...)!` it would write passes up",
    );
    let nested =
        "fn f(read: flags.Parsed) -> int | (IoError | ParseError):\n  read.getInt(\"port\") catch 3\n";
    left_whole(
        "no-flag-error-nested",
        &leave_program("", "", nested, "(f(parsed) catch 0)"),
        "the function can't return a FlagError, which the `flags.values(...)!` it would write passes up",
    );
}

#[test]
fn a_site_in_a_closure_or_across_lines_is_left() {
    let closure = "fn f(read: flags.Parsed) -> int:\n  [1, 2].map(n => n.add(read.getInt(\"port\") catch 7, saturate)).length()\n";
    left_whole("closure", &leave_program("", "", closure, "f(parsed)"), "it is inside a closure");
    let lines = "fn f(read: flags.Parsed) -> int:\n  read.getInt(\n    \"port\"\n  ) catch 7\n";
    left_whole(
        "lines",
        &leave_program("", "", lines, "f(parsed)"),
        "the site spans lines, so it is not written from its text",
    );
}

#[test]
fn a_method_a_one_line_body_and_an_existing_struct_are_left() {
    let holder = "struct Holder:\n  n: int\n\n  fn port(self, read: flags.Parsed) -> int:\n    self.n.add(read.getInt(\"port\") catch 7, saturate)\n\n";
    let f = "fn f(read: flags.Parsed) -> int:\n  Holder(n: 0).port(read)\n";
    left_whole(
        "method",
        &leave_program("", holder, f, "f(parsed)"),
        "its function is not a free function of the file, so no struct goes beside it",
    );
    let inline = "fn f(read: flags.Parsed) -> int: read.getInt(\"port\") catch 7\n";
    left_whole(
        "inline",
        &leave_program("", "", inline, "f(parsed)"),
        "its body starts on the line of its signature",
    );
    let taken = "struct FGiven:\n  x: int = 0\n\n";
    let f = "fn f(read: flags.Parsed) -> int:\n  read.getInt(\"port\") catch 7\n";
    left_whole("taken", &leave_program("", taken, f, "f(parsed)"), "a struct named `FGiven` exists");
}

#[test]
fn a_file_whose_imports_share_a_line_is_left() {
    let f = "fn f(read: flags.Parsed) -> int:\n  formatMs(0).length().add(read.getInt(\"port\") catch 7, saturate)\n";
    left_whole(
        "imports",
        &leave_program("import lsc/time.{formatMs}\n", "", f, "f(parsed)"),
        "the file's imports are not one module to a line",
    );
}

#[test]
fn an_interpolated_default_is_not_a_literal_and_is_left() {
    // `f'a${...}'` is evaluated where it is caught, not copied as a default.
    let f = "fn f(read: flags.Parsed) -> int:\n  (read.getString(\"name\") catch f'a${\"b\"}').length()\n";
    left_whole("interpolated", &leave_program("", "", f, "f(parsed)"), "the default is not a literal");
}

//! `lsc doc`: the reference ships in the binary, `lsc --help` names it on
//! its first line, and a failed compile ends with one line that names it.
//! The check that each capability operation the Rust
//! lsc's checker knew leads to its topic read that checker's sources, and
//! went with them.

#[path = "support/code_mask.rs"]
mod code_mask;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/str_spelling.rs"]
mod str_spelling;

use std::process::{Command, Output};
use str_spelling::str_spelling;

const REFERENCE: &str = include_str!("../docs/reference.md");
const GUIDE: &str = include_str!("../docs/lightscript.md");
const LINE: &str = "the language reference: `lsc doc`, and one topic of it: `lsc doc <topic>`";
const GUIDE_LINE_START: &str = "New to LightScript? `lsc doc guide` is the language by example";

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The topic names, from the index that `lsc doc` prints.
fn names() -> Vec<String> {
    let index = text(&lsc(&["doc"]).stdout);
    let (_, list) = index.split_once(" KB):\n\n").expect("the topic list");
    list.lines().filter_map(|l| l.split_whitespace().next()).map(str::to_string).collect()
}

#[test]
fn help_names_the_guide_then_the_reference_first() {
    let help = lsc(&["--help"]);
    assert!(help.status.success());
    let help = text(&help.stdout);
    let mut lines = help.lines();
    assert!(lines.next().is_some_and(|l| l.starts_with(GUIDE_LINE_START)), "{help}");
    assert_eq!(lines.next(), Some(LINE), "{help}");
}

/// `lsc doc guide` prints docs/lightscript.md whole, and `lsc doc` alone
/// names it on its first line.
#[test]
fn guide_prints_the_one_page_doc() {
    let out = lsc(&["doc", "guide"]);
    assert!(out.status.success());
    let guide = text(&out.stdout);
    assert_eq!(guide.lines().next(), GUIDE.lines().next());
    assert_eq!(guide.lines().next(), Some("# LightScript in one page"));
    assert_eq!(guide.trim_end(), GUIDE.trim_end());
    let index = text(&lsc(&["doc"]).stdout);
    assert!(index.starts_with(GUIDE_LINE_START), "{index}");
}

#[test]
fn each_topic_prints_its_section_and_all_prints_the_file() {
    let names = names();
    assert_eq!(names.len(), REFERENCE.lines().filter(|l| l.starts_with("## ")).count(), "{names:?}");
    for name in &names {
        let out = lsc(&["doc", name]);
        assert!(out.status.success(), "lsc doc {name}");
        let section = text(&out.stdout);
        assert!(section.starts_with("## "), "lsc doc {name}: {section}");
        assert!(REFERENCE.contains(section.trim_end()), "lsc doc {name} is not a section of the file");
    }
    assert_eq!(text(&lsc(&["doc", "all"]).stdout), REFERENCE);
    let wrong = lsc(&["doc", "nope"]);
    assert!(!wrong.status.success());
    assert!(text(&wrong.stderr).contains("no topic `nope`"));
}

#[test]
fn a_failed_compile_ends_with_one_reference_line() {
    let dir = std::env::temp_dir().join(format!("lsc-doc-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("bad.lsc");
    std::fs::write(&bad, "fn main():\n  x: int = 1\n  y: str = x\n  z: bool = x\n").unwrap();
    let good = dir.join("good.lsc");
    std::fs::write(&good, "fn main():\n  print(1)\n").unwrap();
    for command in ["check", "run"] {
        let out = lsc(&[command, "--dev", bad.to_str().unwrap()]);
        assert!(!out.status.success());
        let stderr = text(&out.stderr);
        assert_eq!(stderr.matches(LINE).count(), 1, "lsc {command}: {stderr}");
        assert_eq!(stderr.lines().last(), Some(LINE), "lsc {command}: {stderr}");
        let fine = lsc(&[command, "--dev", good.to_str().unwrap()]);
        assert!(fine.status.success());
        assert!(!text(&fine.stderr).contains(LINE), "lsc {command} on a good program");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A failed `check` or `run` whose output holds two or more overflow
/// errors says how many above the `lsc doc` line, so an agent fixes them
/// all before the next build (doc_topics.lsc, `overflowCountLine`); with
/// one, the `lsc doc` line follows the errors alone.
#[test]
fn a_failed_compile_counts_its_overflow_sites() {
    let dir = std::env::temp_dir().join(format!("lsc-doc-overflow-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let three = dir.join("three.lsc");
    std::fs::write(
        &three,
        "fn total(xs: List<int>, extra: int) -> int:\n  let sum = 0\n  for x in xs:\n    now sum = sum + x\n  sum - extra\n\nfn branch(a: int, b: int, c: bool) -> int:\n  v = if c: a * b else: 0\n  v\n\nfn main[log]():\n  _ <= log.out(total([1, 2], 3).text())\n  _ <= log.out(branch(1, 2, true).text())\n",
    )
    .unwrap();
    let one = dir.join("one.lsc");
    std::fs::write(
        &one,
        "fn add(a: int, b: int) -> int:\n  a + b\n\nfn main[log]():\n  _ <= log.out(add(1, 2).text())\n",
    )
    .unwrap();
    let doc = "the language reference on this error: `lsc doc integers`; all topics: `lsc doc`";
    let count = "3 overflow sites above, all from this one check: fix every one before the next build, each as its line says (`a.add(b, saturate)`, `wrap` or `checked`), or bound the operands";
    for command in ["check", "run"] {
        let out = lsc(&[command, "--dev", three.to_str().unwrap()]);
        assert!(!out.status.success());
        let stderr = text(&out.stderr);
        let lines: Vec<&str> = stderr.lines().collect();
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.contains(" does not overflow `int`") && l.contains(": error: "))
                .count(),
            3,
            "lsc {command}: {stderr}"
        );
        assert_eq!(lines[lines.len() - 2..], [count, doc], "lsc {command}: {stderr}");
        let out = lsc(&[command, "--dev", one.to_str().unwrap()]);
        assert!(!out.status.success());
        let stderr = text(&out.stderr);
        assert!(!stderr.contains("overflow sites above"), "lsc {command}: {stderr}");
        assert_eq!(stderr.lines().last(), Some(doc), "lsc {command}: {stderr}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn several_topics_print_in_order() {
    let out = lsc(&["doc", "lists", "Maps"]);
    assert!(out.status.success());
    let headings: Vec<String> =
        text(&out.stdout).lines().filter(|l| l.starts_with("## ")).map(str::to_string).collect();
    assert_eq!(headings, ["## Lists", "## Maps"]);
    let wrong = lsc(&["doc", "lists", "nope"]);
    assert!(!wrong.status.success());
    assert!(wrong.stdout.is_empty());
    assert!(text(&wrong.stderr).contains("no topic `nope`"));
}

/// What `lsc doc <word>` prints for a word that is no topic's name: the
/// line that says where it leads, and the topic. Panics, naming `word`, if
/// it fails, or if the topic is not a section of the reference or does not
/// hold `name`.
fn pointed(word: &str, name: &str) -> (String, String) {
    let out = lsc(&["doc", word]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "lsc doc {word}: {}", text(&out.stderr));
    let (note, topic) = stdout.split_once("\n\n").unwrap_or_else(|| panic!("lsc doc {word}: {stdout:.300}"));
    assert!(!note.starts_with("## ") && topic.starts_with("## "), "lsc doc {word}: {stdout:.300}");
    assert!(REFERENCE.contains(topic.trim_end()), "lsc doc {word}: not a section of the reference");
    assert!(holds(topic, name), "lsc doc {word}: the topic does not name `{name}`: {note}");
    (note.to_string(), topic.to_string())
}

/// What `lsc doc <word>` prints when `word` is a topic's name or alias:
/// that topic, with no line before it. RC3 gives some packages and
/// capabilities topics of their own, as `lsc doc json` and `lsc doc fs`.
/// S2-19 gives an operation a doc of its own, as `## fs.readTextStrict, from
/// ...`, and a package with no topic a list of its items, as
/// `## lsc/path`: each starts with `## ` and `name`. Otherwise, as
/// `pointed`, the line that says where `word` leads, and the topic. Either
/// way, the topic holds `name`.
fn shown(word: &str, name: &str) -> (Option<String>, String) {
    let out = lsc(&["doc", word]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "lsc doc {word}: {}", text(&out.stderr));
    if !stdout.starts_with("## ") {
        let (note, topic) = pointed(word, name);
        return (Some(note), topic);
    }
    let own = |rest: &str| rest.starts_with('\n') || rest.starts_with(", from ");
    if stdout.strip_prefix("## ").and_then(|rest| rest.strip_prefix(name)).is_some_and(own) {
        return (None, stdout);
    }
    assert!(REFERENCE.contains(stdout.trim_end()), "lsc doc {word}: not a section of the reference");
    assert!(holds(&stdout, name), "lsc doc {word}: the topic does not name `{name}`: {stdout:.100}");
    (None, stdout)
}

/// Whether `text` holds `name` as a whole name: no letter, digit, `_`, `.`
/// or `/` on either side, so `fs.read` is not found inside `fs.readTextStrict`.
fn holds(text: &str, name: &str) -> bool {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '/';
    text.match_indices(name).any(|(at, _)| {
        !text[..at].chars().next_back().is_some_and(part)
            && !text[at + name.len()..].chars().next().is_some_and(part)
    })
}

/// Each package in `lib/`, as `json` or `lsc/json`, prints a topic that
/// names it as `lsc/json`: its own, as `lsc doc json`,
/// or its items (S2-19), as `lsc doc path`, or "Libraries", after a line
/// that names it. Each has a row in Libraries' package table.
#[test]
fn each_bundled_package_leads_to_the_libraries_topic() {
    let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lib");
    let mut packages: Vec<String> = std::fs::read_dir(&lib)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|dir| dir.join("package.lsc").is_file())
        .map(|dir| dir.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    packages.sort();
    assert!(packages.len() >= 10, "only {} packages in lib/: {packages:?}", packages.len());
    // Each has a row in the topic's package table, where `lsc doc
    // <package>`'s list of items points (lsc/page had none).
    let missing: Vec<&String> =
        packages.iter().filter(|p| !REFERENCE.contains(&format!("\n| `lsc/{p}` |"))).collect();
    assert!(missing.is_empty(), "packages with no row in docs/reference.md's package table: {missing:?}");
    for package in &packages {
        let full = format!("lsc/{package}");
        // `log` is the capability's name before it is lsc/log's (S2-06).
        let words: &[&str] = if package == "log" { &[&full] } else { &[package.as_str(), &full] };
        for &word in words {
            if let (Some(note), topic) = shown(word, &full) {
                assert!(topic.starts_with("## Libraries"), "lsc doc {word}: {note}");
                assert!(note.contains(&format!("`{full}`")), "lsc doc {word}: {note}");
            }
        }
    }
    println!("{} packages", packages.len());
}

/// The words an earlier request named: each prints its topic, after one line, or
/// since S2-19 an operation's own doc or a package's items.
#[test]
fn the_named_words_print_their_topic() {
    for (word, name, heading) in [
        ("json", "lsc/json", "## JSON"),
        ("lsc/json", "lsc/json", "## lsc/json"),
        // L8 part 9: `http` is a topic of its own, as `json` is.
        ("http", "lsc/http", "## HTTP"),
        ("lsc/http", "lsc/http", "## lsc/http"),
        ("proc.start", "proc.start", "## proc.start, from `lsc doc capabilities`"),
        ("fs.open", "fs.open", "## fs.open, from `lsc doc files`"),
        ("fs.readTextStrict", "fs.readTextStrict", "## fs.readTextStrict, from `lsc doc files`"),
        ("process", "Process", "## Capabilities"),
        ("task", "task", "## Tasks"),
        ("library", "lsc/json", "## Libraries"),
    ] {
        let (_, topic) = shown(word, name);
        assert!(topic.starts_with(heading), "lsc doc {word}: {topic:.100}");
    }
    // Each topic prints once, in the order first asked for, after the lines
    // of the words that lead to it.
    let out =
        text(&lsc(&["doc", "capabilities", "library", "FS.READTEXTSTRICT", "process", "libraries"]).stdout);
    let headings: Vec<&str> = out.lines().filter(|l| l.starts_with("## ")).collect();
    assert_eq!(headings, ["## Capabilities", "## Libraries"], "{out:.300}");
    assert!(
        out.starts_with("`fs.readTextStrict` is in `lsc doc capabilities`:\n`process` is no topic; the code in `lsc doc capabilities` names `Process` most:\n\n## Capabilities\n"),
        "{out:.300}"
    );
    assert!(
        out.contains("\n\n`library` is no topic; `lsc doc libraries` is:\n\n## Libraries\n"),
        "{out:.300}"
    );
}

/// A word that leads nowhere fails as before, and names the nearest name
/// when one is close. The refusal is an `error:` line, as every one is.
#[test]
fn a_near_miss_names_the_nearest_name() {
    for (word, near) in
        [("intgers", "integers"), ("jsn", "json"), ("lsc/regx", "lsc/regex"), ("proces", "proc")]
    {
        let out = lsc(&["doc", word]);
        assert!(!out.status.success(), "lsc doc {word}");
        let stderr = text(&out.stderr);
        assert!(stderr.contains(&format!("no topic `{word}`; did you mean `{near}`?")), "{stderr:.300}");
    }
    let wrong = lsc(&["doc", "zzzzqq"]);
    assert!(!wrong.status.success());
    let stderr = text(&wrong.stderr);
    assert!(stderr.starts_with("error: lsc doc: no topic `zzzzqq`\n"), "{stderr:.300}");
}

/// A failed compile names the topic that explains its first error, and
/// that topic prints.
#[test]
fn a_failed_compile_names_the_topic_of_its_error() {
    let dir = std::env::temp_dir().join(format!("lsc-doc-topic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cases = [
        ("fn f(b: Bytes, i: int) -> int: b[i]\nfn main(): pass\n", Some("lists")),
        ("fn f(a: int, b: int) -> int: a + b\nfn main(): pass\n", Some("integers")),
        ("fn main():\n  print(\"a\".toUpper())\n", Some("strings")),
        ("fn main():\n  print([1].join(\",\"))\n", Some("lists")),
        // `slice`'s count of arguments: one message for three receivers,
        // each topic by its help line.
        ("fn main():\n  x = [1, 2].slice()\n", Some("lists")),
        ("fn main():\n  x = \"ab\".slice()\n", Some("strings")),
        ("fn main():\n  x = \"ab\".bytes().slice()\n", Some("bytes")),
        ("fn main[args]():\n  print(args.get(0))\n", Some("capabilities")),
        ("fn f[random](n: int) -> int | IoError: random.int(1, n).await\nfn main(): pass\n", Some("random")),
        ("fn main[random, log]():\n  x <= random.token(32)\n", Some("random")),
        ("fn main[random, log]():\n  x <= random.hex(size: 16)\n", Some("random")),
        ("fn main[random, log]():\n  x <= random.bytes(bytes: 4)\n", Some("random")),
        ("fn main():\n  print(int.parse(\"ff\", 16))\n", Some("integers")),
        ("fn main():\n  print(255.text(base: 16))\n", Some("integers")),
        ("fn main():\n  print(7.text(fill: \"0\"))\n", Some("integers")),
        ("fn main():\n  print(7.text(width: 3, fill: \"00\"))\n", Some("integers")),
        ("fn main():\n  print(7.text(width: 3, fill: \"0\", fill: \"1\"))\n", Some("integers")),
        ("fn main():\n  print(0.5.text(radix: 16))\n", Some("floats")),
        ("fn main():\n  print(255.text(radix: 16, fill: \"0\"))\n", Some("integers")),
        ("fn main():\n  print(uint8.parse(\"ff\", radix: 16).text(radix: 2))\n", Some("optional")),
        ("fn main():\n  print(\"ab\".text(width: 4))\n", Some("integers")),
        ("fn main():\n  print(0.5.text(decimals: 101))\n", Some("floats")),
        ("fn main():\n  print(7.text(decimals: 2))\n", Some("floats")),
        ("fn main():\n  print(0.5.toFixed(2))\n", Some("floats")),
        ("fn main():\n  x: str = [\"a\"].get(0)\n  print(x)\n", Some("optional")),
        ("fn main():\n  mut s = \"a\"\n  now s = s + \"b\"\n", Some("values")),
        ("fn main():\n  for i in 0..3:\n    print(i)\n", Some("control")),
        ("import json\n\nfn main(): pass\n", Some("modules")),
        // lsc/tls's roots name its topic (docs/l8-tls.md, part 7).
        (
            "import lsc/tls\n\nfn main() -> null | tls.TlsError:\n  print(tls.parseRoots(\"\".bytes())!.count())\n  null\n",
            Some("tls"),
        ),
        ("fn main():\n  a = true\n  if a && a: print(1)\n", Some("control integers")),
        ("fn main():\n  a = true\n  if !a: print(1)\n", Some("control")),
        ("fn main():\n  x = 1; print(x)\n", Some("control")),
        ("fn main():\n  x: i32 = 1\n", Some("integers")),
        ("fn main():\n  print(len([1]))\n", Some("lists")),
        ("fn main():\n  p = (1, 2)\n  print(p[0])\n", Some("values")),
        ("fn main():\n  print(\"ab\"[0])\n", Some("strings")),
        ("fn f(xs: List<int>) -> int:\n  x = xs.get(0)?\n  x\nfn main(): pass\n", Some("optional")),
        ("let limit = 1\nfn main(): pass\n", Some("program")),
        // A `const` in a function and a
        // test of what an interface value holds. A typed `const` is a
        // computed constant now.
        ("fn main():\n  const limit = 64\n  print(limit)\n", Some("program")),
        (
            "interface Named:\n  name: str\nstruct Dog impl Named:\n  name: str\nstruct Other:\n  m: int\nfn main():\n  n = Dog(name: \"a\") as Named\n  print(n is Other)\n",
            Some("generics"),
        ),
        ("fn main():\n  xs = [1]\n  print(xs.map(fn(x) x))\n", Some("functions")),
        ("fn main():\n  mut xs = [1]\n  xs.push(2)\n", Some("values")),
        ("fn main[stdio]():\n  print(stdio.input.isatty())\n", Some("capabilities")),
        // S2-06: `stdio.error` is fd 2's Stream; `stdio.stderr` names none.
        ("fn main[stdio]():\n  e = stdio.stderr\n", Some("capabilities")),
        ("fn main[stdio]():\n  w = stdio.output.writer(1, 2)\n", Some("streams")),
        ("fn main[stdio]():\n  w = stdio.output.writer()\n  w.close()\n", Some("streams")),
        ("fn main[stdio]():\n  x <= stdio.prompt()\n", Some("streams")),
        ("import lsc/log\nfn main(): pass\n", Some("modules")),
        // An integer type's name as a value; `uint64.max` is its limit
        // since S2-15, and `uint64.minimum` no limit.
        ("fn main():\n  n = uint64\n  print(n)\n", Some("integers")),
        ("fn main():\n  print(uint64.minimum)\n", Some("integers")),
        ("fn main():\n  print(float64.min)\n", Some("floats")),
        ("fn main():\n  mut g = random.seeded(1, 2, 3)\n", Some("random")),
        ("fn main():\n  print(7.popcount())\n", Some("integers")),
        ("fn first(xs: List<int>) -> int?:\n  xs.get(0)\nfn main(): pass\n", Some("optional")),
        ("struct P:\n  x: int\nfn f(p: P | null) -> int: p.x\nfn main(): pass\n", Some("optional")),
        ("struct P:\n  x: int\nfn main():\n  ps: List<P | null> = []\n  print(ps.x)\n", None),
        ("fn main():\n  x: Thing = 1\n", None),
        ("fn main():\n  m = Map(\"a\": 1)\n  print(m[\"a\"])\n", Some("maps")),
        ("fn main():\n  s = Set([1])\n  print(s[0])\n", Some("sets")),
        ("fn main():\n  s = Set([1.5])\n  print(s.length())\n", Some("sets")),
        ("fn main():\n  s = Set(1)\n  print(s)\n", Some("sets")),
        ("fn main():\n  s = set([1])\n  print(s)\n", Some("sets")),
        ("fn main():\n  print([1.5].unique())\n", Some("lists")),
        ("fn main():\n  m: Map<int, int | End> = Map(1: End)\n  print(m.lookup(1))\n", Some("maps")),
        ("fn main():\n  mut m = Map(1: [2])\n  now m[1].push(3)\n", Some("maps")),
        ("fn main():\n  y: str = 1\n", None),
        // S1-13: a task's cancel and `within`.
        ("fn f(n: int) -> int: n\nfn main[task]():\n  h = task f(1)\n  x = h.cancel()\n", Some("tasks")),
        ("fn f(n: int) -> int: n\nfn main[task]():\n  h = task f(1)\n  x <= h.stop()\n", Some("tasks")),
        ("fn f(n: int) -> int: n\nfn main[clock, task]():\n  x <= within(5, f(1))\n", Some("tasks")),
        ("fn f(n: int) -> int: n\nfn main[clock, task]():\n  x = within(ms: 5, f(1))\n", Some("tasks")),
        (
            "fn f(n: int) -> int: n\nfn main[clock, task]():\n  x <= within(timeout_ms: 5, f(1))\n",
            Some("tasks"),
        ),
        ("fn f(n: int) -> int: n\nfn main[task]():\n  h = task f(1)!\n", Some("tasks")),
        // lsc/flags's types name their package's topic (S1-18).
        ("import lsc/flags\n\nfn main():\n  print(flags.command(\"t\", \"\").flags())\n", Some("flags")),
        // ...and lsc/tls_client's (docs/l8-tls.md, part 4).
        (
            "import lsc/tls\nimport lsc/tls_client\n\nfn main():\n  print(tls_client.config(tls.Roots(certificates: [], skipped: [])).withAlpns([]))\n",
            Some("tls"),
        ),
        // lsc/csv's types, and a CSV reader or writer by another
        // language's name, name "CSV" (S2-12).
        (
            "import lsc/csv\n\nfn main():\n  mut p = csv.parser(csv.options())\n  print(p.feed(\"a\".bytes()))\n",
            Some("csv"),
        ),
        ("import lsc/csv\n\nfn main():\n  print(csv.options().separator)\n", Some("csv")),
        ("import lsc/csv\n\nfn main():\n  print(csv.reader(\"a\"))\n", Some("csv")),
        ("fn main():\n  print(parseCSV(\"a,b\"))\n", Some("csv")),
        ("fn main():\n  print(to_csv([[\"a\"]]))\n", Some("csv")),
        // lsc/gzip: an item it lacks, and a compression call or checksum
        // by another language's name, name "Gzip" (batch gzip).
        ("import lsc/gzip\n\nfn main():\n  print(gzip.compress(\"a\".bytes()))\n", Some("gzip")),
        ("fn main():\n  print(gzipSync(\"a\".bytes()))\n", Some("gzip")),
        ("fn main():\n  print(crc32(\"a\".bytes()))\n", Some("gzip")),
        // lsc/time's types and missing items name "Time" (S2-13), which
        // lists their methods.
        ("import lsc/time\n\nfn main():\n  print(time.fromEpochDay(0).dayName())\n", Some("time")),
        ("import lsc/time\n\nfn main():\n  print(time.fromMs(0).year())\n", Some("time")),
        ("import lsc/time\n\nfn main():\n  print(time.now())\n", Some("time")),
        // A strftime pattern given to `format`, whose help line names
        // `strftime` (src/check/menus.rs, `STRFTIME_HELP`); `format` given
        // a `bool` has no such line, and no topic.
        ("import lsc/time\n\nfn main():\n  print(time.fromMs(0).format(\"%Y\"))\n", Some("time")),
        ("import lsc/time\n\nfn main():\n  print(time.fromMs(0).format(true))\n", None),
        ("fn main[clock]():\n  print(clock.monoSeconds())\n", Some("capabilities")),
        // A program's own item may not take a built-in's name, and a built-in method
        // wins over the program's own function of its name: "Names" explains both.
        (
            "struct Watch:\n  path: str\nfn main[fs, log]():\n  w <= fs.watch(\".\")\n  if w is Watch: _ <= log.out(\"yes\") else: _ <= log.out(\"no\")\n",
            Some("names"),
        ),
        (
            "struct ParseError {}\nfn main():\n  n = int.parse(\"zz\")\n  if n is not ParseError: print(n)\n",
            Some("names"),
        ),
        (
            "fn join(xs: List<str>, sep: str) -> str: sep\nfn main():\n  words = [\"a\"]\n  print(words.join(\",\"))\n",
            Some("names"),
        ),
        // A Reader's method on a Stream: "Streams", which explains
        // `s.reader()`; S2-06: a Writer's, as `flush`, too, which explains
        // `s.writer()`; another unknown Stream method keeps "Capabilities".
        ("fn main[stdio]():\n  line <= stdio.input.readLine()\n  print(line)\n", Some("streams")),
        ("fn main[stdio]():\n  for l in stdio.input.lines(): print(l)\n", Some("streams")),
        ("fn main[stdio]():\n  print(stdio.output.flush())\n", Some("streams")),
        ("fn main[stdio]():\n  print(stdio.input.seek(0))\n", Some("capabilities")),
        // `fs.writeAtomic` given a value that may be `null`: narrow it.
        (
            "fn get() -> Bytes | null: null\nfn main[fs]():\n  data = get()\n  r <= fs.writeAtomic(\"x\", data)\n  print(r)\n",
            Some("optional"),
        ),
        ("fn main[fs]():\n  r <= fs.writeAtomic(\"x\", 7)\n  print(r)\n", Some("files")),
        // ...and one that no narrowing makes a String or Bytes has the help
        // line for `7`, and its topic.
        (
            "fn get() -> int | null: null\nfn main[fs]():\n  r <= fs.writeAtomic(\"x\", get())\n  print(r)\n",
            Some("files"),
        ),
        (
            "fn get() -> str | int: 1\nfn main[fs]():\n  r <= fs.writeAtomic(\"x\", get())\n  print(r)\n",
            Some("files"),
        ),
        // `int.parseInt`, `int.toString`: an integer type's name is no value.
        ("fn main():\n  print(int.parseInt(\"12\"))\n", Some("integers")),
        ("fn main():\n  print(int.toString(12))\n", Some("integers")),
        ("fn main():\n  print(int.toText(12))\n", Some("integers")),
    ];
    for (i, (source, topic)) in cases.iter().enumerate() {
        let path = dir.join(format!("case{i}.lsc"));
        std::fs::write(&path, source).unwrap();
        let out = lsc(&["check", "--dev", path.to_str().unwrap()]);
        assert!(!out.status.success(), "{source}");
        let stderr = text(&out.stderr);
        let last = stderr.lines().last().unwrap_or("");
        match topic {
            Some(topic) => {
                assert_eq!(
                    last,
                    format!("the language reference on this error: `lsc doc {topic}`; all topics: `lsc doc`"),
                    "{source}\n{stderr}"
                );
                let args: Vec<&str> = std::iter::once("doc").chain(topic.split_whitespace()).collect();
                assert!(lsc(&args).status.success(), "lsc doc {topic}");
            }
            None => assert_eq!(last, LINE, "{source}\n{stderr}"),
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `lsc doc <name>.<member>` (stdlib S2-19) prints one symbol's doc under a
/// heading that names where it comes from: the rows and paragraphs of the
/// reference that name a built-in type's method, a capability's operation
/// or `math`'s function, or the declaration and comment of an item of a
/// package lsc carries.
#[test]
fn a_symbol_prints_its_own_doc() {
    let cases = [
        ("List.join", "## List.join, from `lsc doc lists`", "| `xs.join(sep)` | `str`"),
        ("String.split", "## String.split, from `lsc doc strings`", "| `split(sep)`"),
        ("Map.remove", "## Map.remove, from `lsc doc maps`", "| `now m.remove(k)` |"),
        ("Bytes.fromHex", "## Bytes.fromHex, from `lsc doc bytes`", "| `Bytes.fromHex(s)`"),
        ("int.parse", "## int.parse, from `lsc doc integers`", "`T.parse(s)`"),
        ("uint8.parse", "## uint8.parse, from `lsc doc integers`", "`T.parse(s)`"),
        (
            "int.compare",
            "## int.compare, from `lsc doc generics`",
            "`fn compare(self, other: Self) -> Ordering`",
        ),
        (
            "fs.readTextStrict",
            "## fs.readTextStrict, from `lsc doc files`, `lsc doc bytes` and `lsc doc commands`",
            "| `fs.readTextStrict(path)` | fs.read |",
        ),
        ("math.cos", "## math.cos, from `lsc doc floats`", "`math.sin`, `cos`"),
        (
            "ed25519.verify",
            "## ed25519.verify, from `lsc doc libraries`",
            "| `ed25519.verify(publicKey, message, signature)` | `bool` |",
        ),
        ("ed25519.key", "## ed25519.key, from `lsc doc libraries`", "| `ed25519.key(seed)`"),
        ("ed25519.generate", "## ed25519.generate, from `lsc doc libraries`", "| `x <= ed25519.generate()`"),
        // Each of these found no doc.
        ("Ed25519Key.sign", "## Ed25519Key.sign, from `lsc doc libraries`", "| `key.sign(message)` |"),
        ("hash.sha256", "## hash.sha256, from `lsc doc crypto`", "| `hash.sha256()`, `hash.sha256(data)`"),
        ("hmac.verify", "## hmac.verify, from `lsc doc crypto`", "hmac.verify("),
        ("hkdf.sha256", "## hkdf.sha256, from `lsc doc crypto`", "hkdf.sha256("),
        ("uuid.v7", "## uuid.v7, from `lsc doc crypto`", "| `x <= uuid.v7()` |"),
        ("uuid.parse", "## uuid.parse, from `lsc doc crypto`", "uuid.parse("),
        ("Writer.flush", "## Writer.flush, from `lsc doc streams`", "| `r <= w.flush()` |"),
        ("Writer.writeLine", "## Writer.writeLine, from `lsc doc streams`", "w.writeLine(text)"),
        ("Rng.int", "## Rng.int, from `lsc doc random`", "| `now rng.int(lo, hi)` |"),
        ("Rng.shuffle", "## Rng.shuffle, from `lsc doc random`", "rng.shuffle("),
        ("Task.cancel", "## Task.cancel, from `lsc doc tasks`", "`r <= h.cancel()` asks the task to stop"),
        (
            "stdio.output.writer",
            "## Stream.writer, from `lsc doc capabilities` and `lsc doc streams`",
            "| `s.writer([buffer_bytes: n])` on a Stream |",
        ),
        // The two ways to write a secret on
        // purpose, each a capability's own operation, with its table row.
        (
            "log.outSecret",
            "## log.outSecret, from `lsc doc capabilities` and `lsc doc secrets`",
            "| `log.outSecret(s)` | log.stdout |",
        ),
        (
            "stdio.output.writeSecret",
            "## stdio.output.writeSecret, from `lsc doc capabilities` and `lsc doc secrets`",
            "| `stdio.output.writeSecret(s)` | stdio.output |",
        ),
        // "Floats" item 7 (S2-15) documents it, by the type's own name.
        ("float64.fromText", "## float64.fromText, from `lsc doc floats`", "`float64.fromText(s)` and"),
        ("float32.fromText", "## float32.fromText, from `lsc doc floats`", "`float32.fromText(s)` give"),
        // A capability's name that `OPERATIONS` does not list.
        (
            "stdio.input",
            "## stdio.input, from `lsc doc capabilities`, `lsc doc streams`, `lsc doc processes` and `lsc doc csv`",
            "| `stdio.input` | stdio | `Stream` for fd 0 |",
        ),
        ("camera.list", "## camera.list, from `lsc doc capabilities`", "| `camera.list()`"),
        (
            "json.parse",
            "## json.parse, from `lsc/json` (lib/json/parse.lsc)",
            "pub fn parse(text: str) -> Doc | JsonError\n",
        ),
        (
            "lsc/path.join",
            "## path.join, from `lsc/path` (lib/path/path.lsc)",
            "pub fn join(...parts: List<str>) -> str\n",
        ),
        ("json.Doc", "## json.Doc, from `lsc/json` (lib/json/doc.lsc)", "Methods: `root`, "),
        (
            "json.Doc.getString",
            "## json.Doc.getString, from `lsc/json` (lib/json/doc.lsc)",
            "fn getString(self, i: int, key: str) -> str | JsonError\n",
        ),
        (
            "flags.boolFlag",
            "## flags.boolFlag, from `lsc/flags` (lib/flags/flags.lsc)",
            "pub fn boolFlag(name: str",
        ),
        // S2-18: a type with no method list opens on its own item, before
        // `select`'s, which only uses the method.
        ("Ticker.next", "## Ticker.next, from `lsc doc tasks`", "\n\n11. `t = clock.tickerMs(n)` makes"),
        (
            "Semaphore.acquire",
            "## Semaphore.acquire, from `lsc doc tasks`",
            "\n\n12. `s = Semaphore(permits: n)`",
        ),
        (
            "List.parallelMap",
            "## List.parallelMap, from `lsc doc lists`",
            "| `xs.parallelMap(x => e, limit: n)` |",
        ),
    ];
    for (symbol, heading, has) in cases {
        let out = lsc(&["doc", symbol]);
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "lsc doc {symbol}: {}", text(&out.stderr));
        assert_eq!(stdout.lines().next(), Some(heading), "lsc doc {symbol}:\n{stdout}");
        // A declaration quoted from source may spell the string type
        // `String` or `str` (`lsc fix --str`); doc prose compares exactly.
        assert!(
            declarations_spelled(&stdout).contains(&declarations_spelled(has)),
            "lsc doc {symbol} has no {has:?}:\n{stdout}"
        );
    }
    // A table row is the method's own and comes whole from the reference.
    let join = text(&lsc(&["doc", "List.join"]).stdout);
    let row = join.lines().find(|l| l.starts_with("| `xs.join")).unwrap();
    assert!(REFERENCE.lines().any(|l| l == row), "{row}");
    // `find` is not `findIndex`: a row names a member by its whole name.
    let find = text(&lsc(&["doc", "List.find"]).stdout);
    assert!(!find.contains("| `xs.findIndex"), "{find}");
    // Several symbols, and a topic among them, print in order.
    let both = text(&lsc(&["doc", "List.join", "maps"]).stdout);
    let headings: Vec<&str> = both.lines().filter(|l| l.starts_with("## ")).collect();
    assert_eq!(headings, ["## List.join, from `lsc doc lists`", "## Maps"]);
}

/// `text` with `str_spelling` applied to its declaration lines alone (a
/// line that starts, after its indent and any `pub `, with `fn `,
/// `struct `, `error struct `, `type `, `interface ` or `enum `), the lines
/// `lsc doc` copies from source; prose and table rows stay as written. A
/// signature over several lines is respelled on its first line only: its
/// continuation lines (parameters, `) -> T`) are not. The language's full
/// list of top-level forms is tests/compiler_lsc2_link_cache.rs's
/// `is_declaration`; a new declaration form goes in both.
fn declarations_spelled(text: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| {
            let code = line.trim_start();
            let code = code.strip_prefix("pub ").unwrap_or(code);
            let declares = ["fn ", "struct ", "error struct ", "type ", "interface ", "enum "]
                .iter()
                .any(|start| code.starts_with(start));
            if declares { str_spelling(line) } else { line.to_string() }
        })
        .collect()
}

#[test]
fn declarations_spelled_respells_declarations_only() {
    let text = "## x\nA String of text.\npub fn f(s: String) -> String\n| `String` |\n";
    assert_eq!(
        declarations_spelled(text),
        "## x\nA String of text.\npub fn f(s: str) -> str\n| `String` |\n"
    );
}

/// A package lsc carries with no topic of its own lists its items.
#[test]
fn a_package_without_a_topic_lists_its_items() {
    let out = lsc(&["doc", "path"]);
    assert!(out.status.success());
    let stdout = text(&out.stdout);
    assert_eq!(stdout.lines().next(), Some("## lsc/path"));
    assert!(
        declarations_spelled(&stdout).contains("\npub fn join(...parts: List<str>) -> str\n"),
        "{stdout}"
    );
    assert!(stdout.contains("`lsc doc path.<name>`"), "{stdout}");
    // A topic's name ignores case, and so does a package's.
    let upper = lsc(&["doc", "Path"]);
    assert!(upper.status.success(), "{}", text(&upper.stderr));
    assert_eq!(upper.stdout, out.stdout);
}

/// A package with target twins (lib/wasm's cost.native.lsc and
/// cost.js.lsc, which define the same `pub` items) lists each item once.
#[test]
fn a_package_with_target_twins_lists_each_item_once() {
    let out = lsc(&["doc", "wasm"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert_eq!(stdout.matches("pub fn copiesOnWrite() -> bool").count(), 1, "{stdout}");
}

/// Each method that `lsc doc Writer.nope`, `Task.nope` and `Rng.nope`
/// list has a doc of its own.
#[test]
fn each_listed_method_of_writer_task_and_rng_has_a_doc() {
    let methods = [
        ("Writer", &["write", "writeText", "writeLine", "flush"][..]),
        ("Task", &["cancel", "then"][..]),
        ("Rng", &["int", "float", "bytes", "shuffle"][..]),
    ];
    for (ty, names) in methods {
        for name in names {
            let word = format!("{ty}.{name}");
            let out = lsc(&["doc", &word]);
            assert!(out.status.success(), "lsc doc {word}: {}", text(&out.stderr));
            assert!(text(&out.stdout).starts_with(&format!("## {word}, from ")), "lsc doc {word}");
        }
    }
}

/// A crypto builtin's namespace alone, as `lsc doc hmac`, is `lsc doc
/// crypto`, and `lsc doc ed25519` is `lsc doc libraries`, as `lsc doc
/// math` is `lsc doc floats`: the topic, with no line before it.
#[test]
fn a_crypto_namespace_alone_is_its_topic() {
    for (word, topic) in [
        ("hash", "crypto"),
        ("hmac", "crypto"),
        ("hkdf", "crypto"),
        ("uuid", "crypto"),
        ("ed25519", "libraries"),
    ] {
        let out = lsc(&["doc", word]);
        assert!(out.status.success(), "lsc doc {word}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), text(&lsc(&["doc", topic]).stdout), "lsc doc {word}");
    }
}

/// A misspelt topic or symbol fails, prints nothing on stdout, and names
/// the one it most likely means; a name too far from any gets no guess.
#[test]
fn an_unknown_symbol_names_the_one_meant() {
    let cases = [
        ("lisst", "lsc doc: no topic `lisst`; did you mean `lists`?"),
        // A package lsc carries is a guess too, and `path` is not `math`.
        ("paht", "lsc doc: no topic `paht`; did you mean `path`?"),
        (
            "ed25519.verfy",
            "lsc doc: `ed25519` has no function `verfy`: did you mean `lsc doc ed25519.verify`?\n`ed25519` has `ed25519.key`, `ed25519.generate`, `ed25519.publicKey`, `ed25519.verify`; `lsc doc libraries` describes them",
        ),
        (
            "stido.input",
            "lsc doc: no type, capability or package `stido`: did you mean `lsc doc stdio.input`?",
        ),
        ("stdio.inpt", "lsc doc: `stdio` has no operation `inpt`: did you mean `lsc doc stdio.input`?"),
        (
            "task.spawn",
            "lsc doc: the capability `task` has no documented operation `spawn`\n`lsc doc capabilities` describes `task`",
        ),
        ("List.jion", "lsc doc: `List` has no method `jion`: did you mean `lsc doc List.join`?"),
        (
            "stdio.output.wirter",
            "lsc doc: `Stream` has no method `wirter`: did you mean `lsc doc Stream.writer`?",
        ),
        // One edit from `write` and from `writer`: `writer` keeps all five
        // letters in order.
        (
            "stdio.output.writr",
            "lsc doc: `Stream` has no method `writr`: did you mean `lsc doc Stream.writer`?",
        ),
        (
            "Writer.nope",
            "lsc doc: `Writer` has no method `nope`\n`Writer` has the methods `write`, `writeText`, `writeLine`, `flush`\n",
        ),
        ("Task.nope", "lsc doc: `Task` has no method `nope`\n`Task` has the methods `cancel`, `then`\n"),
        (
            "Rng.nope",
            "lsc doc: `Rng` has no method `nope`\n`Rng` has the methods `int`, `float`, `bytes`, `shuffle`\n",
        ),
        ("uuid.v8", "lsc doc: `uuid` has no function `v8`"),
        ("Lsit.join", "lsc doc: no type, capability or package `Lsit`: did you mean `lsc doc List.join`?"),
        ("fs.readTxt", "lsc doc: `fs` has no operation `readTxt`: did you mean `lsc doc fs.readTextStrict`?"),
        ("json.parsee", "lsc doc: `lsc/json` has no item `parsee`: did you mean `lsc doc json.parse`?"),
        ("nosuch.x", "lsc doc: no type, capability or package `nosuch`\n"),
        ("List.size", "lsc doc: `List` has no method `size`\n"),
        ("List.", "lsc doc: `List.` names no symbol: write a type, capability or package"),
    ];
    for (word, says) in cases {
        let out = lsc(&["doc", word]);
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "lsc doc {word}");
        assert!(out.stdout.is_empty(), "lsc doc {word}");
        assert!(stderr.contains(says), "lsc doc {word}: expected {says:?} in\n{stderr}");
    }
}

/// A lib item documented with a `'''` docstring prints that text as its
/// help, as a plain comment above it did: the
/// docstring's lines, without the quotes or their indentation.
#[test]
fn a_docstring_is_a_lib_items_help() {
    let out = lsc(&["doc", "lsc/path.join"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let shown = text(&out.stdout);
    assert!(
        shown.ends_with(
            "```\n\nThe parts joined with `/`, skipping empty ones, then cleaned:\n`join(\"a\", \"b/\", \"../c\")` is `a/c`. A part that starts with `/` does\nnot restart the path, as it does in Python: `join(\"a\", \"/b\")` is `a/b`,\nas in Go and Node. `..` can still climb out of the first part:\n`join(\"/srv\", \"../etc\")` is `/etc`; check with `isWithin`. With no\nnon-empty part the result is `.`, as in Node; Go's `Join` gives the\nempty string there.\n"
        ),
        "{shown}"
    );
    assert!(!shown.contains("'''"), "{shown}");
}

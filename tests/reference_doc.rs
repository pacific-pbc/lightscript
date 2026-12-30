//! docs/reference.md, docs/lightscript.md, the one-page
//! guide for coding agents, docs/lightscript-complete.md, the complete one,
//! and README.md stay true: each example runs as written.
//!
//! 1. Every ```` ```lsc ```` block runs with `lsc run main.lsc`, and prints
//!    the ```` ```output ```` block that follows it. A block with
//!    `// file:` lines runs with `lsc run .`. A `// run: lsc ...` line in
//!    the block gives the command instead, as
//!    `// run: lsc run --dev main.lsc` for an example that uses `print`.
//!    The command runs as written, in the block's source directory. A
//!    `// exit: N` line sets the exit status it expects (0 by default).
//! 2. Every ```` ```lsc-check ```` block passes `lsc check main.lsc`; it is
//!    code that needs a device or another OS, such as the GPU.
//! 3. Every ```` ```lsc-error ```` block fails `lsc check` with the message of
//!    its `// error:` line. A `// fix:` line is a comment for the reader;
//!    docs/lightscript-complete.md must have one in each such block.
//!    Each block is a dev build, unless a `// build: prod` line makes it a
//!    prod build.
//! 4. A `// file: path` line in a block starts another file of the program;
//!    the lines before the first one are `main.lsc`.
//! 5. A ```` ```lsc-fragment ```` block is part of a program, such as one
//!    function or a few statements. The tests skip it.
//! 6. docs/lightscript.md stays within its budget of 10,000 tokens, and
//!    docs/lightscript-complete.md, the complete one loaded whole into a
//!    model's context, within 62,000 bytes (about 21,900 tokens).
//! 7. The `lightscript` skill's examples run too.
//! 8. A `ts` highlighter may precede any LightScript kind, for example
//!    ```` ```ts lsc ````. Verification uses the second word; GitHub uses
//!    the first word for syntax highlighting.
//!
//! The check that docs/reference.md names every capability operation and
//! handle method, which read them from the Rust lsc's checker, went with
//! its sources.

mod cpu_limit;

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// A doc whose examples the tests run, with the fewest examples of each
/// kind it holds, so a broken fence cannot skip them all, and how many
/// tests share its runnable examples (`examples_print`).
struct Doc {
    path: &'static str,
    text: &'static str,
    runs: usize,
    errors: usize,
    shards: usize,
}

/// Its examples, as one test, took 243 s in our CI's run of main 1379bffb
/// on Nov 7 2026, so three tests share them (`examples_print_shards!`).
const REFERENCE: Doc = Doc {
    path: "docs/reference.md",
    text: include_str!("../docs/reference.md"),
    runs: 15,
    errors: 10,
    shards: 3,
};

/// Its examples, as one test, took 134 s in the same run, so two tests
/// share them too.
const ONE_PAGE: Doc = Doc {
    path: "docs/lightscript.md",
    text: include_str!("../docs/lightscript.md"),
    runs: 20,
    errors: 5,
    shards: 2,
};

/// The complete reference by example, loaded whole into a model's context
/// (Nov 24 2026): each section with a short
/// example, and the common mistakes with their right form.
const COMPLETE: Doc = Doc {
    path: "docs/lightscript-complete.md",
    text: include_str!("../docs/lightscript-complete.md"),
    runs: 32,
    errors: 26,
    shards: 3,
};

/// v3 (Nov 27) cut it to about 21,800 tokens, since open models on repo
/// tasks pay the doc on every turn and mostly stop on turns or context. At
/// the Qwen3.6 count of 2.83 bytes a token, this limit is about
/// 21,900 tokens; growing it back needs the tokenizer numbers to show the gain.
const COMPLETE_BYTES: usize = 62_000;

/// The one-page guide's budget is 10,000 tokens. With
/// no tokenizer on the build host the task ran on, the task set this byte limit in its place.
const ONE_PAGE_BYTES: usize = 34_000;

/// The README's runnable tour and compile-time error example.
const README: Doc =
    Doc { path: "README.md", text: include_str!("../README.md"), runs: 3, errors: 1, shards: 1 };

/// The `lightscript` skill that a consumer-update script copies into each consumer
/// and every agent machine loads (the Rust lsc's src/skill_tests.rs
/// checked its lists of reserved words until 14f0e75ac9): an example for
/// Waiting, Arithmetic, Core rules, Struct fields and Frontends.
const SKILL: Doc = Doc {
    path: ".claude/skills/lightscript/SKILL.md",
    text: include_str!("../.claude/skills/lightscript/SKILL.md"),
    runs: 5,
    errors: 0,
    shards: 1,
};

/// The skill's complete owned-name list must include every core name the
/// checker reserves, including bounds that are not value types.
#[test]
fn skill_lists_the_checkers_core_builtin_names() {
    let modules = include_str!("../compiler/lsc/modules.lsc");
    let (_, names) = modules.split_once("fn builtinNames() -> List<str>:").expect("builtinNames");
    let (_, names) = names.split_once("mut names = [\n").expect("builtin name list");
    let (names, _) = names.split_once("\n  ]").expect("end of builtin name list");
    let names: Vec<_> = names
        .lines()
        .map(|line| {
            line.trim()
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .expect("one quoted builtin per line")
        })
        .collect();
    assert!(names.len() > 100, "the builtin name list was not read whole");
    let (_, owned_names) = SKILL
        .text
        .split_once("3. No top-level type or function, in any module, may reuse one of")
        .expect("owned-name list item");
    let (owned_names, _) = owned_names.split_once("\n4. ").expect("end of owned-name list item");
    let missing: Vec<_> =
        names.into_iter().filter(|name| !owned_names.contains(&format!("`{name}`"))).collect();
    assert!(missing.is_empty(), "{} omits builtin names: {missing:?}", SKILL.path);
}

/// A builtin spelling can also be a keyword: the shadowing advice must
/// preserve the keyword and print/debugText exceptions for bindings.
#[test]
fn skill_keeps_keyword_exceptions_to_builtin_shadowing() {
    let (_, names) = SKILL
        .text
        .split_once("3. No top-level type or function, in any module, may reuse one of")
        .expect("owned-name list item");
    let (names, _) = names.split_once("\n4. ").expect("end of owned-name list item");
    let names = names.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        names.contains("A local or parameter may take one, except item 1's keywords and item 4's names."),
        "{} must preserve binding-name exceptions in its builtin shadowing advice",
        SKILL.path
    );
    assert!(names.contains("A method may take one except `End`."), "End stays reserved for methods");
    assert!(!names.contains("A local, parameter or method may take one"));
}

/// Automatic fixing changes sources and exit statuses differently by
/// command; agents must not mistake a repaired build for unchanged code.
#[test]
fn skill_distinguishes_automatic_fix_commands() {
    let (_, fix) = SKILL.text.split_once("## lsc fix\n").expect("lsc fix section");
    let fix = fix.split("\n## ").next().expect("lsc fix body");
    let fix = fix.split_whitespace().collect::<Vec<_>>().join(" ");
    for claim in [
        "`lsc build` and `lsc check` fix in place",
        "exits 3, not 0",
        "the next run of the edited source exits 0",
        "`lsc run` fixes a scratch copy",
        "keeps the program's exit status",
        "no fix log, lock or one-time note in the checkout",
        "`LSC_FIX_RUN_WRITES=on` makes `lsc run` fix in place",
        "`lsc test` never fixes",
    ] {
        assert!(fix.contains(claim), "{} must explain: {claim}", SKILL.path);
    }
    assert!(!fix.contains("the command exits as the second run does"));
}

/// CPU time for one check, as tests/golden.rs allows.
const LIMIT: Duration = Duration::from_secs(20);

/// CPU time for one `lsc run`, which builds the program and then runs it.
/// The example that imports `lsc/json`, `lsc/regex`, `lsc/sha256` and
/// `lsc/path` builds in about 8 s in a release build on a build host, and
/// `lsc/http` with `lsc/jsonpath` in about 22 s; a debug build of `lsc` is
/// slower. Both limits are well over `cpu_limit::LOADED_SMT_FACTOR` times
/// the costliest example's time alone (`QUIET_LARGEST_RUN`,
/// `QUIET_LARGEST_CHECK`; `the_limits_leave_room_on_a_loaded_smt_host`).
const BUILD_LIMIT: Duration = Duration::from_secs(120);

/// The CPU time that the costliest `lsc run` of an example took alone,
/// with no cache, as cargo's `CARGO_PKG_NAME=lsc` and the test's
/// `LSC_RUN_CACHE=off` give it: 4.5 s, lsc2's stage 2 as `lsc`. On
/// a CI host (Intel Xeon Platinum 8375C, 32 cores, 64 threads) in a
/// 16-CPU scope at host loads of 0.3 to 1.3, Nov 12 2026, main da872373,
/// one test and one example (`WORKERS` runs four) at a time with 2 CPU
/// workers, as a CI test thread's share gives (tests/support/pick_jobs.rs).
const QUIET_LARGEST_RUN: Duration = Duration::from_secs(5);

/// The CPU time that the costliest `lsc check` of an example took alone,
/// as `QUIET_LARGEST_RUN`: 0.95 s.
const QUIET_LARGEST_CHECK: Duration = Duration::from_secs(1);

/// At most four children at once (the brief's `--test-threads 4`).
const WORKERS: usize = 4;

/// The fence kinds that start with `lsc`.
const KINDS: [&str; 4] = ["lsc", "lsc-check", "lsc-error", "lsc-fragment"];

/// Markdown highlighters supported before a verified LightScript kind.
const HIGHLIGHTERS: [&str; 1] = ["ts"];

/// Extracts the verification kind without letting a misspelled or misplaced
/// LightScript token silently turn a checked example into an ignored fence.
fn fence_kind(info: &str, doc: &str, line: usize) -> String {
    let words: Vec<&str> = info.split_whitespace().collect();
    match words.as_slice() {
        [kind] if KINDS.contains(kind) => return (*kind).to_string(),
        [highlight, kind] if HIGHLIGHTERS.contains(highlight) && KINDS.contains(kind) => {
            return (*kind).to_string();
        }
        _ => {}
    }
    assert!(
        !words.iter().any(|word| word.to_ascii_lowercase().starts_with("lsc")),
        "{doc}:{line}: invalid LightScript fence info `{info}`: expected a bare kind from {KINDS:?} \
         or an allowed highlighter from {HIGHLIGHTERS:?} followed by one kind"
    );
    info.trim().to_string()
}

struct Block {
    doc: &'static str,
    kind: String,
    line: usize,
    body: String,
}

/// The fenced blocks of the doc, with the line each body starts on. A
/// LightScript kind may be bare or follow an allowed highlighter. Any other
/// placement or spelling of a token starting with `lsc` is an error: the
/// tests would skip such a block. An indented fence, as in a list item,
/// loses its indentation from each line.
fn blocks(doc: &Doc) -> Vec<Block> {
    let mut out = Vec::new();
    // The open fence: its kind, the line its body starts on, its
    // indentation, and the lines so far.
    let mut open: Option<(String, usize, &str, Vec<&str>)> = None;
    for (index, line) in doc.text.lines().enumerate() {
        match open.take() {
            None => {
                let text = line.trim_start();
                if let Some(info) = text.strip_prefix("```") {
                    let kind = fence_kind(info, doc.path, index + 1);
                    open = Some((kind, index + 2, &line[..line.len() - text.len()], Vec::new()));
                }
            }
            Some((kind, start, indent, mut lines)) => {
                if line.trim() == "```" {
                    out.push(Block { doc: doc.path, kind, line: start, body: lines.join("\n") + "\n" });
                } else {
                    let inner = if line.trim().is_empty() { Some("") } else { line.strip_prefix(indent) };
                    let inner = inner.unwrap_or_else(|| {
                        panic!("{}:{}: a line indented less than its fence", doc.path, index + 1)
                    });
                    lines.push(inner);
                    open = Some((kind, start, indent, lines));
                }
            }
        }
    }
    assert!(open.is_none(), "{}: a fence is not closed", doc.path);
    out
}

#[test]
fn bare_and_highlighted_fences_keep_the_verification_kind() {
    for kind in KINDS {
        assert_eq!(fence_kind(kind, "example.md", 1), kind);
        assert_eq!(fence_kind(&format!("ts {kind}"), "example.md", 1), kind);
        assert_eq!(fence_kind(&format!("  ts\t{kind}  "), "example.md", 1), kind);
    }
    for info in ["", "output", "sh", "ts", "text other"] {
        assert_eq!(fence_kind(info, "example.md", 1), info);
    }
}

#[test]
fn highlighted_fences_preserve_indentation_body_and_output() {
    let doc = Doc {
        path: "example.md",
        text: "intro\n  ```ts lsc\n  fn main[log]():\n    log(42)\n  ```\n  ```output\n  42\n  ```\n",
        runs: 1,
        errors: 0,
        shards: 1,
    };
    let all = blocks(&doc);
    let (runs, checks) = examples(&doc, &all);
    assert_eq!(runs.len(), 1);
    assert!(checks.is_empty());
    assert_eq!(runs[0].0.line, 3);
    assert_eq!(runs[0].0.body, "fn main[log]():\n  log(42)\n");
    assert_eq!(runs[0].1.body, "42\n");
}

#[test]
fn invalid_light_script_fence_tokens_fail_closed() {
    for info in [
        "lsc-typo",
        "LSC",
        "ts LSC",
        "ts lsc-typo",
        "lsc ts",
        "lsc extra",
        "python lsc",
        "output lsc",
        "ts extra lsc",
        "ts lsc extra",
        "ts lsc lsc-check",
        "ts extra LsC-typo",
        "lsc-check lsc",
        "lscfoo",
    ] {
        let panic = std::panic::catch_unwind(|| fence_kind(info, "example.md", 7)).expect_err(info);
        let message = panic.downcast_ref::<String>().expect("a formatted panic message");
        assert!(message.contains("example.md:7: invalid LightScript fence info"), "{message}");
        assert!(message.contains(info), "{message}");
    }
}

fn directive<'a>(body: &'a str, key: &str) -> Option<&'a str> {
    let key = format!(" {key}:");
    body.lines().find_map(|l| comments::directive(l.trim(), &key)).map(str::trim)
}

/// Writes the block's files into a directory named by a hash of its doc,
/// its line and its text, so a changed block never meets an old file, and
/// two blocks of the same text, which tests that run at once may write (a
/// shard of docs/reference.md's and one of docs/lightscript.md's), never
/// share one. Returns the source directory.
fn write_program(block: &Block) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    block.doc.hash(&mut hasher);
    block.line.hash(&mut hasher);
    block.body.hash(&mut hasher);
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("reference_doc")
        .join(format!("{:016x}", hasher.finish()));
    let src = root.join("src");
    let mut files: Vec<(String, String)> = vec![("main.lsc".to_string(), String::new())];
    for line in block.body.lines() {
        if let Some(name) = comments::directive(line, " file:") {
            files.push((name.trim().to_string(), String::new()));
        } else {
            let text = &mut files.last_mut().unwrap().1;
            text.push_str(line);
            text.push('\n');
        }
    }
    for (name, text) in files {
        let path = src.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    src
}

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

/// The source that a reader names: `main.lsc`, or `.` for a block of
/// several files, since `lsc run main.lsc` reads `main.lsc` alone.
fn source_arg(block: &Block) -> &'static str {
    if directive(&block.body, "file").is_some() { "." } else { "main.lsc" }
}

/// The command that runs the block, word by word, as the doc shows it: its
/// `// run:` line, or `lsc run` and `source_arg`.
fn run_words(block: &Block) -> Vec<String> {
    let line = directive(&block.body, "run")
        .map_or_else(|| format!("lsc run {}", source_arg(block)), str::to_string);
    let words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
    assert!(
        words.first().is_some_and(|w| w == "lsc"),
        "{}:{}: a `// run:` line starts with `lsc`",
        block.doc,
        block.line
    );
    words
}

/// `lsc` with `args`, in `src`, with no run cache and no diagnostics log.
fn lsc_in(src: &Path, args: &[String]) -> Command {
    let mut command = lsc();
    command.args(args).current_dir(src).env("LSC_RUN_CACHE", "off").env("LSC_DIAGNOSTICS_LOG", "off");
    command
}

fn limited(cmd: &mut Command, block: &Block) -> std::process::Output {
    limited_to(cmd, block, LIMIT)
}

fn limited_to(cmd: &mut Command, block: &Block, limit: Duration) -> std::process::Output {
    cpu_limit::run(cmd.stdin(Stdio::null()), limit)
        .unwrap_or_else(|error| panic!("{}:{}: {error}", block.doc, block.line))
}

/// Runs `check` over `items`, `WORKERS` at a time, and returns the failures
/// in the order of `items`.
fn in_parallel<T: Sync>(items: &[T], check: impl Fn(&T) -> Option<String> + Sync) -> Vec<String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(index) else { break };
                    if let Some(message) = check(item) {
                        results.lock().unwrap().push((index, message));
                    }
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, message)| message).collect()
}

/// Sets the umask to 022 for the children, as tests/golden.rs does.
fn pin_umask() {
    #[cfg(target_os = "macos")]
    type Mode = u16;
    #[cfg(not(target_os = "macos"))]
    type Mode = u32;
    unsafe extern "C" {
        fn umask(mask: Mode) -> Mode;
    }
    // SAFETY: umask(2) only sets the process's file mode creation mask.
    unsafe {
        umask(0o022);
    }
}

/// One test for each shard of a doc's examples (`examples_print`), so that
/// nextest runs them at once, and `EXAMPLE_SHARDS`, the doc and shard of
/// each. Each name keeps `examples_print_their_output`.
macro_rules! examples_print_shards {
    ($($test:ident: $doc:ident $shard:literal),* $(,)?) => {
        /// The doc and shard that each `*examples_print_their_output_shard_*`
        /// test runs.
        const EXAMPLE_SHARDS: &[(&Doc, usize)] = &[$((&$doc, $shard)),*];
        $(
            #[test]
            fn $test() {
                examples_print(&$doc, $shard);
            }
        )*
    };
}

examples_print_shards!(
    examples_print_their_output_shard_0: REFERENCE 0,
    examples_print_their_output_shard_1: REFERENCE 1,
    examples_print_their_output_shard_2: REFERENCE 2,
    one_page_examples_print_their_output_shard_0: ONE_PAGE 0,
    one_page_examples_print_their_output_shard_1: ONE_PAGE 1,
    complete_examples_print_their_output_shard_0: COMPLETE 0,
    complete_examples_print_their_output_shard_1: COMPLETE 1,
    complete_examples_print_their_output_shard_2: COMPLETE 2,
);

#[test]
fn readme_examples_print_their_output() {
    examples_print(&README, 0);
}

#[test]
fn readme_error_examples_fail_with_their_message() {
    errors_fail(&README);
}

#[test]
fn skill_examples_print_their_output() {
    examples_print(&SKILL, 0);
}

/// The `*examples_print_their_output*` tests take each example of each doc
/// once: one test for each shard of `0..doc.shards`, and those shards hold
/// each runnable example and each checked-only example once.
#[test]
fn the_example_shards_take_each_example_once() {
    let listed = |doc: &Doc| -> Vec<usize> {
        EXAMPLE_SHARDS.iter().filter(|(d, _)| d.path == doc.path).map(|&(_, shard)| shard).collect()
    };
    for (doc, shards) in [
        (&REFERENCE, listed(&REFERENCE)),
        (&ONE_PAGE, listed(&ONE_PAGE)),
        (&COMPLETE, listed(&COMPLETE)),
        (&README, vec![0]),
        (&SKILL, vec![0]),
    ] {
        assert_eq!(shards, (0..doc.shards).collect::<Vec<_>>(), "{}", doc.path);
        let all = blocks(doc);
        let (runs, checks) = examples(doc, &all);
        let mut taken_runs: Vec<usize> =
            shards.iter().flat_map(|&s| share(&runs, s, doc.shards)).map(|(block, _)| block.line).collect();
        taken_runs.sort_unstable();
        assert_eq!(taken_runs, runs.iter().map(|(block, _)| block.line).collect::<Vec<_>>(), "{}", doc.path);
        let mut taken_checks: Vec<usize> =
            shards.iter().flat_map(|&s| share(&checks, s, doc.shards)).map(|block| block.line).collect();
        taken_checks.sort_unstable();
        assert_eq!(taken_checks, checks.iter().map(|block| block.line).collect::<Vec<_>>(), "{}", doc.path);
    }
}

#[test]
fn error_examples_fail_with_their_message() {
    errors_fail(&REFERENCE);
}

#[test]
fn one_page_error_examples_fail_with_their_message() {
    errors_fail(&ONE_PAGE);
}

#[test]
fn complete_error_examples_fail_with_their_message() {
    errors_fail(&COMPLETE);
}

#[test]
fn complete_fits_its_budget() {
    let bytes = COMPLETE.text.len();
    println!("{}: {bytes} bytes", COMPLETE.path);
    assert!(
        bytes <= COMPLETE_BYTES,
        "{} is {bytes} bytes, over its {COMPLETE_BYTES}-byte budget (about 21,900 tokens): cut it, and leave the \
         detail to docs/reference.md",
        COMPLETE.path
    );
}

/// No example of the complete doc lists `log` in `main` without a `log.`
/// or bare `log(` call: `lsc check` gives no warning for a `log` that a `print` stands beside, and such an
/// example taught models to add `[log]` and swap a `--dev` program's
/// `print` for `log.out` (79 of 146 first tries on Qwen with v1).
#[test]
fn complete_examples_list_log_in_main_only_where_they_use_it() {
    let mut wrong = Vec::new();
    for block in blocks(&COMPLETE) {
        if block.kind != "lsc" && block.kind != "lsc-check" {
            continue;
        }
        let lists_log = block.body.lines().any(|line| {
            line.trim_start()
                .strip_prefix("fn main[")
                .and_then(|rest| rest.split_once(']'))
                .is_some_and(|(caps, _)| caps.split(',').any(|c| c.trim() == "log"))
        });
        // A bare `log(x)` (`log.info(x)`) is a call of `log` too, as
        // `log.error(x)` is: not `math.log(x)` or a name that ends in `log`.
        let calls_bare_log = block.body.match_indices("log(").any(|(at, _)| {
            !block.body[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
        });
        if lists_log && !block.body.contains("log.") && !calls_bare_log {
            wrong.push(format!(
                "{}:{}: `main` lists `log` and nothing calls `log.` or `log(`: drop it",
                block.doc, block.line
            ));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn one_page_fits_its_budget() {
    let bytes = ONE_PAGE.text.len();
    println!("{}: {bytes} bytes", ONE_PAGE.path);
    assert!(
        bytes <= ONE_PAGE_BYTES,
        "{} is {bytes} bytes, over its {ONE_PAGE_BYTES}-byte budget (10,000 tokens): cut it, and leave the \
         detail to docs/reference.md",
        ONE_PAGE.path
    );
}

/// The commands a reader copies from each doc: a dev `print` example says
/// `--dev`, since `lsc run` alone is a prod build and refuses `print`.
#[test]
fn run_lines_name_the_dev_build_where_print_needs_it() {
    for doc in [&REFERENCE, &ONE_PAGE, &COMPLETE, &README] {
        let runs: Vec<Block> = blocks(doc).into_iter().filter(|b| b.kind == "lsc").collect();
        for block in &runs {
            let words = run_words(block);
            let dev = words.get(2).is_some_and(|w| w == "--dev");
            assert_eq!(
                dev,
                block.body.contains("print("),
                "{}:{}: `{}`: `--dev` goes right after `lsc run` exactly when the example uses `print`",
                block.doc,
                block.line,
                words.join(" ")
            );
        }
    }
}

/// The doc's runnable examples, each `lsc` block with the `output` block
/// after it, and its checked-only `lsc-check` blocks, in the doc's order:
/// at least `doc.runs` runnable ones.
fn examples<'a>(doc: &Doc, all: &'a [Block]) -> (Vec<(&'a Block, &'a Block)>, Vec<&'a Block>) {
    let mut runs: Vec<(&Block, &Block)> = Vec::new();
    let mut checks: Vec<&Block> = Vec::new();
    for (index, block) in all.iter().enumerate() {
        match block.kind.as_str() {
            "lsc" => {
                let output = all.get(index + 1).filter(|next| next.kind == "output").unwrap_or_else(|| {
                    panic!("{}:{}: an `lsc` block needs an `output` block next", doc.path, block.line)
                });
                runs.push((block, output));
            }
            "lsc-check" => checks.push(block),
            _ => {}
        }
    }
    assert!(runs.len() >= doc.runs, "{}: only {} runnable examples", doc.path, runs.len());
    (runs, checks)
}

/// Every `shards`th of `items` from the `shard`th.
fn share<T: Copy>(items: &[T], shard: usize, shards: usize) -> Vec<T> {
    items.iter().copied().skip(shard).step_by(shards).collect()
}

/// Whether lsc's output warns of a capability a function holds and never
/// uses: "and never uses it", or "them" for two or more
/// (compiler/lsc/typer_sites.lsc).
fn holds_unused(stderr: &str) -> bool {
    stderr.contains("and never uses it") || stderr.contains("and never uses them")
}

/// The `shard`th of the doc's `doc.shards` shares of its examples
/// (`share`): each runnable one prints its `output` block and exits as its
/// `// exit:` line says, and each checked-only one passes `lsc check`. The
/// doc's whole list, with its count, is checked in every shard.
fn examples_print(doc: &Doc, shard: usize) {
    assert!(shard < doc.shards, "{}: shard {shard} of {}", doc.path, doc.shards);
    pin_umask();
    let all = blocks(doc);
    let (runs, checks) = examples(doc, &all);
    let runs = share(&runs, shard, doc.shards);
    let checks = share(&checks, shard, doc.shards);
    let mut failures = in_parallel(&runs, |(block, output)| {
        let src = write_program(block);
        let words = run_words(block);
        let run = limited_to(&mut lsc_in(&src, &words[1..]), block, BUILD_LIMIT);
        let stdout = String::from_utf8_lossy(&run.stdout);
        let actual: Vec<&str> = stdout.lines().collect();
        let expected: Vec<&str> = output.body.lines().collect();
        let status: i32 = directive(&block.body, "exit").map_or(0, |s| s.parse().unwrap());
        let stderr = String::from_utf8_lossy(&run.stderr);
        if (doc.path == README.path || doc.path == ONE_PAGE.path) && stderr.contains("warning:") {
            return Some(format!(
                "{}:{}: the example must run without warnings:\n{stderr}",
                block.doc, block.line
            ));
        }
        if doc.path == COMPLETE.path && holds_unused(&stderr) {
            return Some(format!(
                "{}:{}: the example holds a capability it never uses, which teaches a model to add it: drop it\n{stderr}",
                block.doc, block.line
            ));
        }
        if actual != expected || run.status.code() != Some(status) {
            return Some(format!(
                "{}:{}: `{}`: expected {:?} (exit {status}), got {:?} (exit {:?})\nstderr: {}",
                block.doc,
                block.line,
                words.join(" "),
                expected,
                actual,
                run.status.code(),
                String::from_utf8_lossy(&run.stderr)
            ));
        }
        None
    });
    failures.extend(in_parallel(&checks, |block| {
        let src = write_program(block);
        let args = ["check".to_string(), source_arg(block).to_string()];
        let check = limited(&mut lsc_in(&src, &args), block);
        let stderr = String::from_utf8_lossy(&check.stderr);
        if (doc.path == README.path || doc.path == ONE_PAGE.path) && stderr.contains("warning:") {
            return Some(format!(
                "{}:{}: the example must check without warnings:\n{stderr}",
                block.doc, block.line
            ));
        }
        if doc.path == COMPLETE.path && holds_unused(&stderr) {
            return Some(format!(
                "{}:{}: the example holds a capability it never uses, which teaches a model to add it: drop it\n{stderr}",
                block.doc, block.line
            ));
        }
        (!check.status.success()).then(|| format!("{}:{}: check failed:\n{stderr}", block.doc, block.line))
    }));
    println!(
        "{}: {} examples run, {} checked only (shard {shard} of {})",
        doc.path,
        runs.len(),
        checks.len(),
        doc.shards
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

fn errors_fail(doc: &Doc) {
    let errors: Vec<Block> = blocks(doc).into_iter().filter(|b| b.kind == "lsc-error").collect();
    assert!(errors.len() >= doc.errors, "{}: only {} error examples", doc.path, errors.len());
    let failures = in_parallel(&errors, |block| {
        let expected = directive(&block.body, "error").filter(|e| !e.is_empty()).unwrap_or_else(|| {
            panic!("{}:{}: an `lsc-error` block needs a non-empty `// error:`", block.doc, block.line)
        });
        // The complete doc teaches each mistake with its right form: its
        // `// fix:` line, which is prose and not compiled, must be there.
        assert!(
            doc.path != COMPLETE.path || directive(&block.body, "fix").is_some_and(|f| !f.is_empty()),
            "{}:{}: each `lsc-error` block of the complete doc needs a non-empty `// fix:`",
            block.doc,
            block.line
        );
        let src = write_program(block);
        // `// build: prod` checks without `--dev`, for an error only a prod
        // build gives, such as a `print`.
        let mut command = lsc();
        command.arg("check");
        if directive(&block.body, "build") != Some("prod") {
            command.arg("--dev");
        }
        let check = limited(command.arg(&src), block);
        let stderr = String::from_utf8_lossy(&check.stderr);
        (check.status.success() || !stderr.contains(expected)).then(|| {
            format!(
                "{}:{}: expected error {expected:?}, got status {:?}, stderr:\n{stderr}",
                block.doc,
                block.line,
                check.status.code()
            )
        })
    });
    println!("{}: {} error examples", doc.path, errors.len());
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// `BUILD_LIMIT` and `LIMIT` leave the costliest examples room on a loaded
/// CI host with two threads per core (`cpu_limit::LOADED_SMT_FACTOR`),
/// where a fixed limit failed other suites' builds and checks
/// (compiler_lsc_gaps and compiler_lsc_check_jobs, Nov 11
/// 2026).
#[test]
fn the_limits_leave_room_on_a_loaded_smt_host() {
    let factor = cpu_limit::LOADED_SMT_FACTOR;
    assert!(
        BUILD_LIMIT >= QUIET_LARGEST_RUN * factor,
        "BUILD_LIMIT is {BUILD_LIMIT:?}: a loaded CI host with two threads per core takes {factor} times the {QUIET_LARGEST_RUN:?} the costliest run takes alone"
    );
    assert!(
        LIMIT >= QUIET_LARGEST_CHECK * factor,
        "LIMIT is {LIMIT:?}: a loaded CI host with two threads per core takes {factor} times the {QUIET_LARGEST_CHECK:?} the costliest check takes alone"
    );
}

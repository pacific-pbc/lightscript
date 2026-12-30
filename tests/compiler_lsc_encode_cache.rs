//! lsc's encode cache (compiler/lsc/encode_cache.lsc, compiler/codegen/keep_x86.lsc): a build for
//! x86_64 keeps each function's encoded bytes, keyed by its ops with
//! their numbers as slots, and an edit build encodes only the units whose
//! key changed.
//!
//! 1. Each field of each op is in its unit's key (`keyOp`), so a new field
//!    can't reach the encoder unkeyed.
//! 2. Each field of `X86`, what the encoder reads beside the ops, has an
//!    audit line in keep_x86.lsc that says how the key holds it.
//! 3. An edit that changes a string, and one that adds a function before
//!    others and so moves their numbers, each keep units and give the
//!    bytes a build without the cache gives; `LSC_ENCODE_CACHE=verify`
//!    finds every kept unit the same as encoding it again.
//! 4. `LSC_ENCODE_CACHE=off` keeps no unit and gives the same bytes; a
//!    value other than `off`, `verify` and `on` is refused.
//! 5. A damaged pack is a miss, not a failed build.
//! 6. Early cutoff: the pack is
//!    keyed by encode's reach digest, not lsc's whole identity, unless
//!    `LSC_EARLY_CUTOFF=off` or the lane's `early-cutoff-off` file says
//!    otherwise; `=verify` checks every kept unit.
//! 7. `LSC_FUNC_ALIGN=off` (functions on 32, not 64) keys the build apart
//!    and takes no unit kept with it on, and its bytes are a build's
//!    without the cache; back on, the build gives the on bytes again.
//! 8. `LSC_ENCODE_LEAN` on and off, each also with `LSC_FRONT_DROP_NODES=0`,
//!    give the same bytes on a cold and an edit build, and each edit build
//!    reads the stored pack; each build's `encode runs:` line says whether
//!    the encode freed the runs.
//! 9. An edit that adds a drop function before another moves the other's
//!    word (its place in the program's table, compiler/lsc/drop_table.lsc)
//!    in a function the edit left alone; the edit build still gives the
//!    bytes of a build without the cache, and the program runs.

#[path = "support/comments.rs"]
mod comments;
#[path = "support/docstrings.rs"]
mod docstrings;

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc as lsc_bound;

fn source(path: &str) -> String {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()))
}

/// The lines of the top-level item that starts with `header`, up to the
/// next line at column 0 that is neither blank, a comment nor the `)` that
/// closes a header lsc fmt wrote over several lines.
fn item<'a>(text: &'a str, header: &str) -> Vec<&'a str> {
    let mut lines = text.lines().skip_while(|line| !line.starts_with(header));
    let first = lines.next().unwrap_or_else(|| panic!("no `{header}`"));
    let mut out = vec![first];
    out.extend(lines.take_while(|line| {
        line.is_empty() || line.starts_with(' ') || line.starts_with(')') || comments::is_comment(line)
    }));
    out
}

/// The fields of `struct <name>:` in `text`, `mut` or not.
fn fields_of(text: &str, name: &str) -> Vec<String> {
    let text = docstrings::blank_docstrings(text);
    item(&text, &format!("pub struct {name}:"))
        .iter()
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|rest| !rest.starts_with(' ') && !comments::is_comment(rest) && !rest.starts_with("fn "))
        .map(|rest| rest.strip_prefix("mut ").unwrap_or(rest))
        .filter_map(|rest| rest.split_once(':').map(|(field, _)| field.to_string()))
        .filter(|field| {
            !field.is_empty()
                && field.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
        .collect()
}

/// The ops of `pub type Op = (...)` in compiler/codegen/ops.lsc.
fn op_names(ops: &str) -> Vec<String> {
    let start = ops.find("pub type Op = (").expect("ops.lsc has `pub type Op = (`");
    let rest = &ops[start + "pub type Op = (".len()..];
    let end = rest.find(')').unwrap();
    rest[..end]
        .split(|c: char| c == '|' || c.is_whitespace())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// The text of each `| is <Op>:` arm of `fn keyOp(` in keep_x86.lsc.
fn key_arms(keep: &str) -> Vec<(String, String)> {
    let lines = item(keep, "fn keyOp(");
    let mut out: Vec<(String, String)> = Vec::new();
    for line in lines {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("| is ") {
            let name = rest.trim_end_matches(':').to_string();
            out.push((name, String::new()));
        } else if let Some((_, text)) = out.last_mut() {
            text.push_str(line);
            text.push('\n');
        }
    }
    out
}

#[test]
fn each_field_of_each_op_is_in_its_key() {
    let ops = source("compiler/codegen/ops.lsc");
    let keep = source("compiler/codegen/keep_x86.lsc");
    let arms = key_arms(&keep);
    let names = op_names(&ops);
    assert!(names.len() >= 30, "found only {names:?} in `pub type Op`");
    let mut missing = Vec::new();
    for name in &names {
        let Some((_, arm)) = arms.iter().find(|(arm, _)| arm == name) else {
            missing.push(format!("{name} (no arm)"));
            continue;
        };
        for field in fields_of(&ops, name) {
            if !arm.contains(&format!("op.{field}")) {
                missing.push(format!("{name}.{field}"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "{missing:?} are not in `keyOp` (compiler/codegen/keep_x86.lsc). The encode cache keeps a \
         unit's code by a key of its ops, so a field the encoder may read must be in it: write it \
         in its op's arm, as a slot where it names a function, op label, data item or string, \
         else as its value, and bump `keepFormat`"
    );
}

/// How keep_x86.lsc's audit may say the key holds a field of `X86`.
/// `unkeyed`: the encoder reads the field only where the unit gets no key
/// (`Unkeyed`), so no kept or spliced unit depends on it.
const CLASSES: [&str; 6] = ["slot", "written", "value", "prefix", "preamble", "unkeyed"];

#[test]
fn each_field_of_x86_has_an_audit_line() {
    let keep = source("compiler/codegen/keep_x86.lsc");
    let mut lines: Vec<(String, String)> = Vec::new();
    for line in keep.lines() {
        let Some(rest) = comments::directive(line, " audit ") else { continue };
        let (name, class) =
            rest.split_once(": ").unwrap_or_else(|| panic!("an audit line with no class: {line}"));
        let field = name.strip_prefix("X86.").unwrap_or_else(|| panic!("an audit line not of X86: {line}"));
        let class = class.split(" (").next().unwrap().trim().to_string();
        assert!(CLASSES.contains(&class.as_str()), "`{line}`: the class is one of {CLASSES:?}");
        lines.push((field.to_string(), class));
    }
    let fields = fields_of(&source("compiler/codegen/target_x86_64.lsc"), "X86");
    assert!(fields.len() >= 10, "found only {fields:?} in `pub struct X86`");
    let missing: Vec<&String> =
        fields.iter().filter(|field| !lines.iter().any(|(f, _)| f == *field)).collect();
    assert!(
        missing.is_empty(),
        "{missing:?} have no `// audit X86.<field>: <class>` line in compiler/codegen/keep_x86.lsc. \
         The encoder reads `X86` beside a unit's ops, so say how the unit's key holds each field: \
         as a slot, as a slot whose value a splice writes, as its value, in the build's prefix, \
         not at all because only the preamble reads it, or not at all because only a unit with \
         no key reads it"
    );
    let gone: Vec<&String> = lines.iter().map(|(f, _)| f).filter(|field| !fields.contains(field)).collect();
    assert!(gone.is_empty(), "the audit lists {gone:?}, which are no field of `X86`");
}

fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-encode-cache")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What `command` printed and how it ended. A copy of lsc that another
/// test thread has just written can be busy for a moment (ETXTBSY), so
/// that is tried again.
fn output_of(command: &mut Command) -> Output {
    for _ in 0..100 {
        match command.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            other => {
                let output = other.unwrap();
                shared_lsc::cpu_limit::check_fault(command.get_program(), &output);
                return output;
            }
        }
    }
    command.checked_output()
}

/// lsc run in `directory`, building main.lsc for x86_64 Linux into
/// `out`, its caches in `directory/cache`, the cache's log on, and `vars`
/// set.
fn build_with(directory: &Path, vars: &[(&str, &str)]) -> Output {
    let mut command = Command::new(lsc_bound());
    command
        .current_dir(directory)
        .env("XDG_CACHE_HOME", directory.join("cache"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_LOWER_CACHE")
        .env_remove("LSC_ENCODE_CACHE")
        .env_remove("LSC_EARLY_CUTOFF")
        .env_remove("LSC_FUNC_ALIGN")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .env_remove("LSC_BUILD_CACHE_MAX_BYTES");
    for (name, value) in vars {
        command.env(name, value);
    }
    output_of(command.args(["build", "--target", "x86_64-linux", "main.lsc", "-o", "out"]))
}

/// The bytes the build wrote and its log.
fn outcome(directory: &Path, vars: &[(&str, &str)]) -> (Vec<u8>, String) {
    let output = build_with(directory, vars);
    let err = text(&output.stderr);
    assert!(output.status.success(), "the build ({vars:?}) failed: {err}");
    (std::fs::read(directory.join("out")).unwrap(), err)
}

/// The bytes a build of the same text with no cache at all writes.
fn fresh(directory: &Path) -> Vec<u8> {
    outcome(directory, &[("LSC_BUILD_CACHE", "off")]).0
}

/// From the log's `encode cache: kept <hits> of <units> units and checked
/// <checked>, ...` line: hits, units and checked.
fn kept(log: &str) -> (usize, usize, usize) {
    let line = log
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: encode cache: kept "))
        .unwrap_or_else(|| panic!("no `encode cache: kept` line: {log}"));
    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |at: usize| -> usize {
        words[at].trim_end_matches(',').parse().unwrap_or_else(|_| panic!("`{line}`, word {at}"))
    };
    (number(0), number(2), number(6))
}

/// From the log's `encode cache verify: <n> kept units match` line: n.
fn verified(log: &str) -> usize {
    let line = log
        .lines()
        .find_map(|line| line.strip_prefix("lsc build: encode cache verify: "))
        .unwrap_or_else(|| panic!("no `encode cache verify:` line: {log}"));
    line.split_whitespace().next().unwrap().parse().unwrap()
}

const MAIN: &str = "import util

fn main[log]():
  log(util.greeting())
  log(util.twice(3))
  log(util.firstOf([\"a\", \"b\"]) ?: \"\")
  log(util.counted(40))
  total = util.summed([1, 2, 3])
  log(total)
";

const UTIL: &str = "pub fn greeting() -> str:
  \"hello\"

pub fn twice(n: int in 0..1000) -> int:
  n * 2

pub fn firstOf<T>(xs: List<T>) -> T | null:
  xs.get(0)

pub fn counted(n: int in 0..1000) -> int:
  let i = 0
  let total = 0
  while i < n:
    if i.bitAnd(1) == 0: now total = total.add(i, saturate)
    now i = i.add(1, saturate)
  total

pub fn summed(xs: List<int>) -> int:
  let total = 0
  for x in xs:
    now total = total.add(x, saturate)
  total
";

/// A program of two modules, the root and util.
fn program(directory: &Path) {
    std::fs::write(directory.join("main.lsc"), MAIN).unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), UTIL).unwrap();
}

/// `old` in `file`, found exactly once, becomes `new`.
fn edit(directory: &Path, file: &str, old: &str, new: &str) {
    let path = directory.join(file);
    let was = std::fs::read_to_string(&path).unwrap();
    assert_eq!(was.matches(old).count(), 1, "`{old}` in {file}");
    std::fs::write(&path, was.replace(old, new)).unwrap();
}

/// The edits: a string's text, which moves no number, and a function
/// added before the others, which moves the numbers of the functions,
/// labels and strings after it, as T2M does in the build-speed bench, and,
/// with an allocation in `greeting`, the marker site and location of every
/// function after it.
const EDITS: [(&str, &str, &str); 2] = [
    ("a string", "\"hello\"", "\"hello, world\""),
    (
        "a function before the others",
        "pub fn greeting() -> str:\n  \"hello\"\n",
        "pub fn early(n: int in 0..1000) -> int:\n  if n > 3: n * 3 else: n + 1\n\npub fn greeting() -> str:\n  f'hello ${early(2)}'\n",
    ),
];

#[test]
fn an_edit_keeps_units_and_gives_the_bytes_of_a_build_without_the_cache() {
    for (name, old, new) in EDITS {
        let directory = scratch(&format!("edit-{}", name.replace(' ', "-")));
        program(&directory);
        let (_, cold) = outcome(&directory, &[]);
        let (hits, units, _) = kept(&cold);
        assert_eq!(hits, 0, "{name}: a cold build kept units: {cold}");
        assert!(units > 5, "{name}: only {units} units keyed: {cold}");
        edit(&directory, "util/util.lsc", old, new);
        let (bytes, warm) = outcome(&directory, &[]);
        let (hits, units, checked) = kept(&warm);
        assert!(hits + checked < units, "{name}: every unit kept, though one changed: {warm}");
        // Only the units the edit changed are encoded again: the edited
        // function, one it adds, and `main`, which may inline them. Every
        // later function's marker site and location moved, which its kept
        // entry takes (keep_x86.lsc, `KeyScratch.lits`).
        let encoded = units - hits - checked;
        assert!(encoded <= 3, "{name}: {encoded} of {units} units encoded again: {warm}");
        assert!(bytes == fresh(&directory), "{name}: the encode cache gave other bytes");
        // Under verify, each kept unit is encoded again and compared.
        edit(&directory, "main.lsc", "log(total)", "log(total.add(1, saturate))");
        let (bytes, verify) = outcome(&directory, &[("LSC_ENCODE_CACHE", "verify")]);
        assert!(
            verify.lines().any(|line| line == "lsc build: cache lookup skipped: LSC_ENCODE_CACHE=verify"),
            "{name}: {verify}"
        );
        assert!(verified(&verify) > 0, "{name}: verify compared no kept unit: {verify}");
        assert!(bytes == fresh(&directory), "{name}: verify gave other bytes");
    }
}

/// One arm of the lean-encode test: its name, its environment and the end of
/// the `encode runs:` line its build says.
type LeanArm = (&'static str, &'static [(&'static str, &'static str)], &'static str);

/// The lean encode (`LSC_ENCODE_LEAN`, the default) and `LSC_ENCODE_LEAN=off`
/// give the same executable on a cold build and on an edit build; the pack
/// each stores is whole and read by the edit build, which keeps the units
/// it did not change. With `LSC_FRONT_DROP_NODES=0` this small program takes
/// a large program's path, where the encode alone holds the entered runs and
/// its tasks free them beside the join and the link (the `encode runs:` line
/// says which way each build went).
#[test]
fn the_lean_encode_gives_the_same_bytes_and_a_pack_the_next_build_reads() {
    let mut cold_bytes = vec![];
    let mut warm_bytes = vec![];
    let arms: [LeanArm; 4] = [
        ("lean", &[], "kept to the end"),
        ("off", &[("LSC_ENCODE_LEAN", "off")], "kept to the end"),
        ("lean-large", &[("LSC_FRONT_DROP_NODES", "0")], "freed in tasks beside the join and the link"),
        ("off-large", &[("LSC_FRONT_DROP_NODES", "0"), ("LSC_ENCODE_LEAN", "off")], "kept to the end"),
    ];
    for (name, vars, said) in arms {
        let directory = scratch(&format!("lean-{name}"));
        program(&directory);
        let (cold, log) = outcome(&directory, vars);
        assert!(
            log.lines().any(|line| line.ends_with(&format!("encode runs: {said}"))),
            "{name}: no `encode runs: {said}` line: {log}"
        );
        let (hits, units, _) = kept(&log);
        assert_eq!(hits, 0, "{name}: a cold build kept units: {log}");
        assert_eq!(pack_files(&directory).len(), 1, "{name}: no whole pack: {log}");
        edit(&directory, "util/util.lsc", "\"hello\"", "\"hello, world\"");
        let (warm, log) = outcome(&directory, vars);
        let (hits, kept_units, checked) = kept(&log);
        assert!(hits + checked > 0, "{name}: the edit build kept no unit: {log}");
        assert_eq!(kept_units, units, "{name}: another count of units: {log}");
        assert!(warm == fresh(&directory), "{name}: the edit build gave other bytes");
        cold_bytes.push(cold);
        warm_bytes.push(warm);
    }
    for k in 1..cold_bytes.len() {
        assert!(cold_bytes[k] == cold_bytes[0], "arm {k} gave other bytes on a cold build");
        assert!(warm_bytes[k] == warm_bytes[0], "arm {k} gave other bytes on an edit build");
    }
}

#[test]
fn off_keeps_no_unit_and_gives_the_same_bytes() {
    let directory = scratch("off");
    program(&directory);
    let (cold, log) = outcome(&directory, &[("LSC_ENCODE_CACHE", "off")]);
    assert!(!log.contains("encode cache"), "{log}");
    assert!(pack_files(&directory).is_empty(), "off stored a pack");
    assert!(cold == fresh(&directory));
}

/// A program of one file with no imports and no manifest, which build.lsc
/// compiles without modules (its `compile` path): util's functions and
/// `main` in main.lsc.
fn alone(directory: &Path) {
    let main = MAIN.replacen("import util\n\n", "", 1).replace("util.", "");
    let text = format!("{}\n{}", UTIL.replace("pub fn ", "fn "), main);
    std::fs::write(directory.join("main.lsc"), text).unwrap();
}

#[test]
fn a_program_of_one_file_keeps_units_too() {
    let directory = scratch("alone");
    alone(&directory);
    let (_, cold) = outcome(&directory, &[]);
    let (hits, units, _) = kept(&cold);
    assert_eq!(hits, 0, "a cold build kept units: {cold}");
    assert!(units > 5, "only {units} units keyed: {cold}");
    edit(&directory, "main.lsc", "\"hello\"", "\"hello, world\"");
    let (bytes, warm) = outcome(&directory, &[]);
    let (hits, units, checked) = kept(&warm);
    assert!(hits + checked > 0, "an edit build of one file kept no unit: {warm}");
    assert!(hits + checked < units, "every unit kept, though one changed: {warm}");
    assert!(bytes == fresh(&directory), "the encode cache gave other bytes");
    // Under verify, such a build reaches the encoding too, and compares.
    edit(&directory, "main.lsc", "\"hello, world\"", "\"hello, there\"");
    let (bytes, verify) = outcome(&directory, &[("LSC_ENCODE_CACHE", "verify")]);
    assert!(verified(&verify) > 0, "verify compared no kept unit: {verify}");
    assert!(bytes == fresh(&directory), "verify gave other bytes");
}

#[test]
fn an_unknown_mode_is_refused() {
    let directory = scratch("unknown");
    program(&directory);
    for cache in ["on", "off"] {
        let output = build_with(&directory, &[("LSC_ENCODE_CACHE", "verfy"), ("LSC_BUILD_CACHE", cache)]);
        let err = text(&output.stderr);
        assert!(!output.status.success(), "LSC_BUILD_CACHE={cache}: built: {err}");
        assert!(err.contains("LSC_ENCODE_CACHE=verfy is not a mode"), "LSC_BUILD_CACHE={cache}: {err}");
    }
}

/// The encode cache's packs in `directory/cache` (encode_cache.lsc,
/// `encodePackVersion`).
fn pack_files(directory: &Path) -> Vec<PathBuf> {
    let dir = directory.join("cache/lsc/build");
    let Ok(listed) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = listed
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let name = path.file_name().unwrap().to_str().unwrap();
            name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .filter(|path| {
            let meta = std::fs::read(path.with_extension("meta")).unwrap_or_default();
            text(&meta).lines().next() == Some("lsc2-encode-pack 2")
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_damaged_pack_is_a_miss() {
    let directory = scratch("damaged");
    program(&directory);
    outcome(&directory, &[]);
    let packs = pack_files(&directory);
    assert_eq!(packs.len(), 1, "one pack: {packs:?}");
    let whole = std::fs::read(&packs[0]).unwrap();
    // Each damage goes with its own edit, so no build's executable is
    // kept from an earlier one and every build encodes.
    let damages = [
        ("cut", whole[..whole.len() / 2].to_vec(), "n * 2 + 1"),
        ("not a pack", b"lsc2-other\n".to_vec(), "n * 2 + 2"),
    ];
    let mut was = "n * 2";
    for (what, bytes, new) in damages {
        std::fs::write(&packs[0], &bytes).unwrap();
        edit(&directory, "util/util.lsc", was, new);
        was = new;
        let (built, log) = outcome(&directory, &[]);
        let (hits, _, _) = kept(&log);
        assert_eq!(hits, 0, "{what}: a damaged pack kept units: {log}");
        assert!(built == fresh(&directory), "{what}: other bytes");
    }
}

/// From the log's `encode cache: ...; early cutoff compared ... by encoder
/// <12 digits>, seed <n>` line: the 12 digits.
fn cutoff_salt(log: &str) -> String {
    log.lines()
        .find_map(|line| {
            line.split_once(", by encoder ")
                .map(|(_, rest)| rest.split(',').next().unwrap_or(rest).trim().to_string())
        })
        .unwrap_or_else(|| panic!("no early cutoff part in the encode cache's line: {log}"))
}

/// The whole number after `"<name>":` in a timings record, or 0.
fn record_field(record: &str, name: &str) -> u64 {
    let mark = format!("\"{name}\":");
    record
        .split_once(&mark)
        .map(|(_, rest)| rest.chars().take_while(|c| c.is_ascii_digit()).collect::<String>())
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(0)
}

/// The file in `directory`'s build cache that turns early cutoff off
/// (encode_cache.lsc, `encodeCutoffTrip`).
fn cutoff_trip(directory: &Path) -> PathBuf {
    directory.join("cache/lsc/build/early-cutoff-off")
}

#[test]
fn early_cutoff_keys_the_pack_by_the_reach_digest_and_off_or_the_lanes_file_by_lsc() {
    let directory = scratch("cutoff");
    program(&directory);
    // Off keys by lsc's own identity, as before step 1: one pack.
    let (_, log) = outcome(&directory, &[("LSC_EARLY_CUTOFF", "off")]);
    assert_eq!(kept(&log).0, 0, "a cold build kept units: {log}");
    let by_own = pack_files(&directory);
    assert_eq!(by_own.len(), 1, "off: one pack: {by_own:?}");
    // On keys by the reach digest: another pack, so the build misses it
    // and keeps nothing.
    edit(&directory, "util/util.lsc", "n * 2", "n * 2 + 1");
    let (bytes, log) = outcome(&directory, &[]);
    assert_eq!(kept(&log).0, 0, "on kept units from off's pack: {log}");
    let both = pack_files(&directory);
    assert_eq!(both.len(), 2, "on: a pack of its own: {both:?}");
    assert!(bytes == fresh(&directory), "on gave other bytes");
    let by_reach: Vec<&PathBuf> = both.iter().filter(|p| !by_own.contains(p)).collect();
    // Its next edit build keeps units from its own pack.
    let first_salt = cutoff_salt(&log);
    edit(&directory, "util/util.lsc", "n * 2 + 1", "n * 2 + 2");
    let (bytes, log) = outcome(&directory, &[]);
    // The cutoff's sample is salted by the encoder's own digest, which
    // reaches the keep and stays with an edit, so the same units are drawn
    // (encode_cache.lsc, `EncodeCutoff.salt`, `encodeCutoffLogPart`).
    let second_salt = cutoff_salt(&log);
    assert!(first_salt.len() == 12 && second_salt.len() == 12, "on: {log}");
    assert_eq!(first_salt, second_salt, "on: the draw's salt moved with an edit: {log}");
    assert!(log.contains(" bytes), 1 in 50 by bytes, by encoder "), "on: {log}");
    assert!(log.contains(", seed "), "on: the draw's seed: {log}");
    let (hits, units, checked) = kept(&log);
    assert!(hits + checked > 0 && hits + checked < units, "on: {log}");
    assert!(bytes == fresh(&directory), "on gave other bytes");
    // Verify checks every kept unit and splices none in.
    edit(&directory, "util/util.lsc", "n * 2 + 2", "n * 2 + 3");
    let timings = directory.join("verify-timings.jsonl");
    let timings_text = timings.to_str().unwrap();
    let (bytes, log) =
        outcome(&directory, &[("LSC_EARLY_CUTOFF", "verify"), ("LSC_TIMINGS_LOG", timings_text)]);
    let (hits, units, checked) = kept(&log);
    assert!(hits == 0 && checked > 0 && checked < units, "verify: {log}");
    assert!(!log.contains("EARLY-CUTOFF-MISMATCH"), "verify: {log}");
    // Its timings record counts the build early cutoff verified, and no
    // mismatch (timings_log.lsc, `early_cutoff_verified`).
    let record = std::fs::read_to_string(&timings).unwrap();
    assert!(record.contains("\"early_cutoff_verified\":1"), "verify's record: {record}");
    // Under verify the cutoff's sample compares every kept unit.
    let compared = record_field(&record, "early_cutoff_units_compared");
    assert!(compared > 0, "verify's record: {record}");
    assert_eq!(compared, record_field(&record, "early_cutoff_units_kept"), "verify's record: {record}");
    assert!(!record.contains("early_cutoff_mismatch"), "verify's record: {record}");
    assert!(!cutoff_trip(&directory).exists(), "verify wrote the lane's file with no mismatch");
    assert!(bytes == fresh(&directory), "verify gave other bytes");
    // The lane's file keys by lsc's own identity again: off's pack.
    std::fs::write(cutoff_trip(&directory), "a test\n").unwrap();
    let reach_pack = std::fs::read(by_reach[0]).unwrap();
    edit(&directory, "util/util.lsc", "n * 2 + 3", "n * 2 + 4");
    let (bytes, log) = outcome(&directory, &[]);
    assert!(kept(&log).0 + kept(&log).2 > 0, "the lane's file: kept nothing from off's pack: {log}");
    assert_eq!(std::fs::read(by_reach[0]).unwrap(), reach_pack, "the lane's file: the reach pack changed");
    assert!(bytes == fresh(&directory), "the lane's file: other bytes");
}

#[test]
fn an_unknown_early_cutoff_mode_is_refused() {
    let directory = scratch("cutoff-unknown");
    program(&directory);
    let output = build_with(&directory, &[("LSC_EARLY_CUTOFF", "verfy")]);
    let err = text(&output.stderr);
    assert!(!output.status.success(), "built: {err}");
    assert!(err.contains("LSC_EARLY_CUTOFF=verfy is not a mode"), "{err}");
}

#[test]
fn a_flip_of_func_align_takes_nothing_kept_under_the_other() {
    let directory = scratch("func-align");
    program(&directory);
    let (on, cold) = outcome(&directory, &[]);
    assert_eq!(kept(&cold).0, 0, "a cold build kept units: {cold}");
    // Off: the build key differs, so it encodes, and every unit's key
    // differs, so none kept on is taken.
    let (off, log) = outcome(&directory, &[("LSC_FUNC_ALIGN", "off")]);
    let (hits, units, _) = kept(&log);
    assert_eq!(hits, 0, "off took units kept on: {log}");
    assert!(units > 5, "only {units} units keyed: {log}");
    assert!(off != on, "functions on 32 and on 64 gave the same bytes");
    let (cold_off, _) = outcome(&directory, &[("LSC_FUNC_ALIGN", "off"), ("LSC_BUILD_CACHE", "off")]);
    assert!(off == cold_off, "off through the caches gave other bytes than off without them");
    // Back on: the on bytes, as a build without the cache gives them.
    let (again, _) = outcome(&directory, &[]);
    assert!(again == on, "back on gave other bytes");
    assert!(on == fresh(&directory), "on gave other bytes than a build without the cache");
}

const DROPS_MAIN: &str = "import util

fn main[log]():
  log(util.names(4).get(1) ?: \"\")
  log(util.count(5))
";

const DROPS_UTIL: &str = "pub fn count(n: int in 0..100) -> int:
  n + 1

pub fn names(n: int in 0..100) -> List<str>:
  [f'x${n}', f'y${n}']
";

/// `count`, made to build a list of lists, whose buffer takes a drops
/// function of its own.
const DROPS_COUNT: &str = "pub fn count(n: int in 0..100) -> int:
  rows = [[n], [n, 1]]
  let total = n
  for row in rows:
    now total = total.add(row.length(), saturate)
  total
";

/// What the program the build wrote printed, once it ended well.
fn ran(directory: &Path) -> String {
    let output = output_of(&mut Command::new(directory.join("out")));
    assert!(output.status.success(), "the program failed: {output:?}");
    text(&output.stdout)
}

/// A drop word is a constant in the code, the drop function's place in the
/// program's table plus 1 (compiler/lsc/drop_table.lsc), so an edit that
/// adds a drop function moves the word of each one after it, in functions
/// the edit did not touch: here `names`, whose list of strings has its
/// drops function, while the edit to `count` adds a list of lists, whose
/// drops function comes first. A kept unit must not carry the old word:
/// the edit build gives a build-without-the-cache's bytes, and runs.
#[test]
fn a_drop_index_an_edit_moves_takes_no_stale_kept_unit() {
    let directory = scratch("drop-index");
    std::fs::write(directory.join("main.lsc"), DROPS_MAIN).unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), DROPS_UTIL).unwrap();
    let (_, cold) = outcome(&directory, &[]);
    assert_eq!(kept(&cold).0, 0, "a cold build kept units: {cold}");
    assert_eq!(ran(&directory), "y4\n6\n");
    edit(&directory, "util/util.lsc", "pub fn count(n: int in 0..100) -> int:\n  n + 1\n", DROPS_COUNT);
    let (bytes, warm) = outcome(&directory, &[]);
    assert!(kept(&warm).0 > 0, "the edit build kept no unit: {warm}");
    assert_eq!(ran(&directory), "y4\n8\n");
    assert!(bytes == fresh(&directory), "the encode cache gave other bytes than a build without it");
}

//! `lsc fix --hand-json` (compiler/lsc/fix_hand_json.lsc): each
//! tests/fix_hand_json/<name>.in.lsc that has a <name>.out.lsc rewrites to
//! it, a second run changes nothing, and the program prints the same bytes
//! before and after; each other fixture is left as it is, with a note naming
//! why, except wrapped.in.lsc, whose key site is rewritten and whose join
//! wrap is left with no note (`a_join_wrap_is_left_out_with_no_note`).
//! `--prove` runs old and new on generated inputs and writes nothing
//! where they differ, which a skewed proof (`LSC_HAND_JSON_PROVE=skew`, for
//! this test) shows.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fix_hand_json")
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(fixtures().join(name)).unwrap()
}

/// A fresh copy of fixture `name`, as `<name>.lsc` in a folder of its own.
fn copy(name: &str) -> (PathBuf, String) {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("fix-hand-json-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = format!("{name}.lsc");
    std::fs::write(dir.join(&file), fixture(&format!("{name}.in.lsc"))).unwrap();
    (dir, file)
}

fn lsc(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_CHECK_CACHE", "off")
        .env("LSC_FIX_LOG", "off");
    for (name, value) in env {
        command.env(name, value);
    }
    command.output().unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The lines of `text` that are the rule's notes.
fn notes(text: &str) -> Vec<String> {
    text.lines().filter(|line| line.contains(": note: hand-built JSON")).map(str::to_string).collect()
}

/// What the program at `dir/file` prints.
fn printed(dir: &Path, file: &str) -> String {
    let out = lsc(dir, &["run", file], &[]);
    assert!(out.status.success(), "{}", stderr(&out));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn each_shape_of_pattern_a_rewrites_proved_once_and_prints_the_same() {
    let (dir, file) = copy("shapes");
    let before = printed(&dir, &file);
    let first = lsc(&dir, &["fix", "--hand-json", "--prove", &file], &[]);
    let said = stderr(&first);
    assert!(first.status.success(), "{said}");
    assert!(said.contains("lsc fix --hand-json --prove: 21 sites, 828 cases, 0 differences\n"), "{said}");
    assert!(said.contains("lsc fix --hand-json: 21 rewritten, 0 left\n"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("shapes.out.lsc"));
    assert_eq!(printed(&dir, &file), before);
    // Two functions that write one shape share its struct.
    assert_eq!(fixture("shapes.out.lsc").matches("struct EventJson:").count(), 1);
    let second = lsc(&dir, &["fix", "--hand-json", &file], &[]);
    assert!(second.status.success(), "{}", stderr(&second));
    assert!(stderr(&second).contains("lsc fix --hand-json: 0 rewritten, 0 left\n"), "{}", stderr(&second));
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("shapes.out.lsc"));
}

#[test]
fn each_shape_of_pattern_a_cond_rewrites_proved_once_and_prints_the_same() {
    let (dir, file) = copy("acond");
    let before = printed(&dir, &file);
    let first = lsc(&dir, &["fix", "--hand-json", "--prove", &file], &[]);
    let said = stderr(&first);
    assert!(first.status.success(), "{said}");
    assert!(said.contains("lsc fix --hand-json --prove: 10 sites, 451 cases, 0 differences\n"), "{said}");
    assert!(said.contains("lsc fix --hand-json: 10 rewritten, 0 left\n"), "{said}");
    // The member under a condition is taken in with its site: no note of its own.
    assert!(!said.contains("hand-built JSON left"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("acond.out.lsc"));
    assert_eq!(printed(&dir, &file), before);
    // Two functions that write one shape share its struct, omitted fields included.
    assert_eq!(fixture("acond.out.lsc").matches("struct RefusalJson:").count(), 1);
    assert_eq!(fixture("acond.out.lsc").matches("@wire(omit: default)").count(), 7);
    assert_eq!(fixture("acond.out.lsc").matches("@wire(omit: null)").count(), 7);
    let second = lsc(&dir, &["fix", "--hand-json", &file], &[]);
    assert!(second.status.success(), "{}", stderr(&second));
    assert!(stderr(&second).contains("lsc fix --hand-json: 0 rewritten, 0 left\n"), "{}", stderr(&second));
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("acond.out.lsc"));
}

#[test]
fn each_conditional_member_it_leaves_has_a_note_saying_which_condition_failed() {
    let (dir, file) = copy("acondleft");
    let out = lsc(&dir, &["fix", "--hand-json", "--prove", &file], &[]);
    let said = stderr(&out);
    assert!(out.status.success(), "{said}");
    let frag = "(A-frag): it is part of an object, not a whole one";
    let comma = "(A-cond): the member's text is not `,\"key\":`: encode writes no comma for a member it leaves out, so only a comma that leads the member writes the same text";
    let condition = "(A-cond): its condition is not a test of one value against `\"\"` or null (`v != \"\"`, `v == \"\"`, `v != null`, `v == null`, `v is null`, `v is not null`, or `\"\"` or null first)";
    let line = |n: u32, what: &str| format!("acondleft.lsc:{n}: note: hand-built JSON left {what}");
    assert_eq!(
        notes(&said),
        [
            line(10, comma),
            line(10, frag),
            line(15, "(A-cond): the member is not one literal key and one value"),
            line(15, frag),
            line(18, comma),
            line(18, frag),
            line(
                22,
                "(A-cond): the tested value is not a local name or a field read of one: the old text reads it twice and the new one once"
            ),
            line(22, frag),
            line(26, "(A-cond): the member writes `a` but the test is on `b`"),
            line(26, frag),
            line(
                30,
                "(A-cond): the member writes a value that is no local name or field read: the old text reads it twice and the new one once"
            ),
            line(30, frag),
            line(
                34,
                "(A-cond): the member is written under the test that says the value is empty or null, where encode leaves it out"
            ),
            line(34, frag),
            line(38, condition),
            line(38, frag),
            line(41, condition),
            line(45, "(A-cond): the member is not one literal key and one value"),
            line(45, frag),
            line(
                49,
                "(A-cond): the member has a value left as A-float: a `float64` is written with `.text()`, whose digits typed encode does not write"
            ),
            line(54, "(A-cond): a member is written under a pipe condition (`if v:` with arms)"),
            line(59, frag),
            line(66, "(A-cond): neither arm of the `if` is `\"\"`, so no member is left out"),
            line(66, frag),
            line(70, "(A-cond): both arms of the `if` are `\"\"`"),
            line(
                75,
                "(A-cond): the tested value is not a local name or a field read of one: the old text reads it twice and the new one once"
            ),
            line(75, frag),
            line(80, "(A-cond): the member's value is itself conditional"),
            line(
                88,
                "(A-cond): the member has a value left as C: a `str` is joined in as it is, which typed encode would quote"
            ),
            line(92, "(A-cond): the member is not one literal key and one value"),
            line(
                96,
                "(A-cond): a conditional member is where a key is due: its comma leads it, so a member before it in its object is needed"
            ),
            line(96, frag),
            line(101, "(A-cond): an arm of the `if` is not one expression"),
            line(105, frag),
        ]
    );
    assert!(said.contains("lsc fix --hand-json: 0 rewritten, 34 left\n"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("acondleft.in.lsc"));
}

#[test]
fn each_shape_of_pattern_j_rewrites_proved_once_and_prints_the_same() {
    let (dir, file) = copy("joined");
    let before = printed(&dir, &file);
    let first = lsc(&dir, &["fix", "--hand-json", "--prove", &file], &[]);
    let said = stderr(&first);
    assert!(first.status.success(), "{said}");
    assert!(said.contains("lsc fix --hand-json --prove: 6 sites, 383 cases, 0 differences\n"), "{said}");
    assert!(said.contains("lsc fix --hand-json: 6 rewritten, 0 left\n"), "{said}");
    assert!(!said.contains("hand-built JSON left"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("joined.out.lsc"));
    assert_eq!(printed(&dir, &file), before);
    // A list of strings, of ints and of bools each become a list field
    // (beside the fixture's own fields of those types).
    let added = |ty: &str| {
        fixture("joined.out.lsc").matches(ty).count() - fixture("joined.in.lsc").matches(ty).count()
    };
    assert_eq!(added(": List<str>\n"), 4);
    assert_eq!(added(": List<int>\n"), 2);
    assert_eq!(added(": List<bool>\n"), 1);
    let second = lsc(&dir, &["fix", "--hand-json", &file], &[]);
    assert!(second.status.success(), "{}", stderr(&second));
    assert!(stderr(&second).contains("lsc fix --hand-json: 0 rewritten, 0 left\n"), "{}", stderr(&second));
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("joined.out.lsc"));
}

#[test]
fn each_list_it_leaves_has_a_note_saying_which_condition_failed() {
    let (dir, file) = copy("joinedleft");
    let out = lsc(&dir, &["fix", "--hand-json", "--prove", &file], &[]);
    let said = stderr(&out);
    assert!(out.status.success(), "{said}");
    let line = |n: u32, what: &str| format!("joinedleft.lsc:{n}: note: hand-built JSON left (J): {what}");
    let mapped = |x: &str| {
        format!(
            "each item is mapped through another function, not `json.quote({x})` or `{x}.text()`, so encode would not write it the same"
        )
    };
    assert_eq!(
        notes(&said),
        [
            line(16, &mapped("n")),
            line(20, "the list is joined with `\", \"`, not the `\",\"` encode writes between items"),
            line(
                25,
                "the list of `ops` is a `str` built before the site, so the rule does not see what it holds"
            ),
            line(29, "`list` is a list of objects written in the text"),
            line(
                33,
                "the list mapped is not a local name or a field read of one (such as a call's result), which the rewrite would pass as the field"
            ),
            line(
                37,
                "the items of a `List<str>` are joined as they are, not each mapped through `json.quote(x)` or `x.text()`"
            ),
            line(41, "a list is joined in with no `[` and `]` right around it"),
            line(45, "the items of `one` are written one by one, not one list joined in"),
            line(49, "the text is a list, not one object"),
            line(
                53,
                "each item is left as A-float: a `float64` is written with `.text()`, whose digits typed encode does not write"
            ),
            line(
                57,
                "`none` is an empty list written in the text, which says nothing of the type of its items"
            ),
            line(61, &mapped("b")),
            line(
                66,
                "the items are mapped through a function value, not a closure `x => json.quote(x)` or `x => x.text()`"
            ),
            line(
                70,
                "the list is a `List<str in 0..8>`, where only a `List<str>` through `json.quote` or a `List<int>` or `List<bool>` through `.text()` is taken"
            ),
            line(76, "the separator of the list is not a literal"),
            line(80, "its list is not written as `xs.map(...)` where the program reads one"),
        ]
    );
    assert!(said.contains("lsc fix --hand-json: 0 rewritten, 16 left\n"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("joinedleft.in.lsc"));
}

#[test]
fn check_counts_by_file_and_writes_nothing() {
    let (dir, file) = copy("shapes");
    let out = lsc(&dir, &["fix", "--hand-json", "--check", &file], &[]);
    let said = stderr(&out);
    assert_eq!(out.status.code(), Some(3), "{said}");
    assert!(said.contains("lsc fix --hand-json: shapes.lsc: 21 would be rewritten, 0 left\n"), "{said}");
    assert!(said.contains("lsc fix --hand-json: 21 would be rewritten, 0 left\n"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("shapes.in.lsc"));
}

/// How many of `text`'s notes there are (the key site's one, in `--check` and in a write), after
/// checking that each is the key site's (line 6, rewritten), none at the wrap's (9).
fn only_key_note(text: &str) -> usize {
    let found = notes(text);
    for note in &found {
        assert!(note.contains("wrapped.lsc:6: note: hand-built JSON rewritten as"), "{text}");
        assert!(!note.contains("wrapped.lsc:9:"), "{text}");
    }
    found.len()
}

/// A join wrap (`"{" + xs.join(",") + "}"` as a function's value) is a site
/// of the check but not of the rewrite: `--check` counts only the key site,
/// the one note is the key site's (line 6), none is at the wrap's line (9),
/// and a write leaves the wrap's text as it was.
#[test]
fn a_join_wrap_is_left_out_with_no_note() {
    let (dir, file) = copy("wrapped");
    let wrap = "fn obj(members: List<str>) -> str:\n  \"{\" + members.join(\",\") + \"}\"\n";
    assert!(fixture("wrapped.in.lsc").contains(wrap));
    let check = lsc(&dir, &["fix", "--hand-json", "--check", &file], &[]);
    let said = stderr(&check);
    assert_eq!(check.status.code(), Some(3), "{said}");
    assert!(said.contains("lsc fix --hand-json: wrapped.lsc: 1 would be rewritten, 0 left\n"), "{said}");
    assert_eq!(only_key_note(&said), 1, "{said}");
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("wrapped.in.lsc"));
    let before = printed(&dir, &file);
    let out = lsc(&dir, &["fix", "--hand-json", &file], &[]);
    let said = stderr(&out);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("lsc fix --hand-json: 1 rewritten, 0 left\n"), "{said}");
    assert_eq!(only_key_note(&said), 1, "{said}");
    let after = std::fs::read_to_string(dir.join(&file)).unwrap();
    assert!(after.contains(wrap), "{after}");
    assert!(!after.contains("\"{\\\"path\\\":\""), "{after}");
    assert_eq!(printed(&dir, &file), before);
}

/// A file it can't write is not claimed: its sites count as left, the run
/// says so and exits 1, and the file is unchanged (a read-only folder).
#[cfg(unix)]
#[test]
fn a_file_it_cannot_write_is_left_and_the_run_exits_1() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, file) = copy("shapes");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let out = lsc(&dir, &["fix", "--hand-json", &file], &[]);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let said = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("lsc fix --hand-json: shapes.lsc: not written; 21 sites counted as left\n"),
        "{said}"
    );
    assert!(said.contains("lsc fix --hand-json: 0 rewritten, 21 left\n"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("shapes.in.lsc"));
}

#[test]
fn each_site_it_leaves_has_a_note_naming_its_pattern() {
    let (dir, file) = copy("left");
    let out = lsc(&dir, &["fix", "--hand-json", "--prove", &file], &[]);
    let said = stderr(&out);
    assert!(out.status.success(), "{said}");
    assert_eq!(
        notes(&said),
        [
            "left.lsc:8: note: hand-built JSON left (A-cond): the tested value is not a local name or a field read of one: the old text reads it twice and the new one once",
            "left.lsc:10: note: hand-built JSON left (A-frag): it is part of an object, not a whole one",
            "left.lsc:16: note: hand-built JSON left (J): the items of a `List<str>` are joined as they are, not each mapped through `json.quote(x)` or `x.text()`",
            "left.lsc:20: note: hand-built JSON left (A-frag): it is part of an object, not a whole one",
            "left.lsc:24: note: hand-built JSON left (A-spaced): the text has a space outside its strings",
            "left.lsc:28: note: hand-built JSON left (A-float): a `float64` is written with `.text()`, whose digits typed encode does not write",
            "left.lsc:32: note: hand-built JSON left (C): a `str` is joined in as it is, which typed encode would quote",
            "left.lsc:36: note: hand-built JSON left (U): a value is joined into the value of `from` between its quotes, so typed encode would escape it",
            "left.lsc:40: note: hand-built JSON left (D): a key is joined in, not written in the text",
            "left.lsc:44: note: hand-built JSON left (template): a template string, which this slice does not rewrite",
            "left.lsc:57: note: hand-built JSON left (A-float): the text writes the number `0.5`, which typed encode would write as an int or not at all",
            "left.lsc:61: note: hand-built JSON left (A): its text overlaps another site's",
            "left.lsc:61: note: hand-built JSON left (A): its text overlaps another site's",
            "left.lsc:66: note: hand-built JSON left (A): a value spans lines, which the rewrite would have to indent again",
        ]
    );
    // The allow-marked writer at line 50 is no site: it has no note.
    assert!(!said.contains("left.lsc:50:"), "{said}");
    assert!(said.contains("lsc fix --hand-json: 0 rewritten, 14 left\n"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("left.in.lsc"));
}

#[test]
fn a_rewrite_that_does_not_check_as_before_is_left() {
    let (dir, file) = copy("recheck");
    let out = lsc(&dir, &["fix", "--hand-json", &file], &[]);
    let said = stderr(&out);
    assert!(out.status.success(), "{said}");
    let found = notes(&said);
    assert_eq!(found.len(), 1, "{said}");
    assert!(
        found[0]
            .starts_with("recheck.lsc:6: note: hand-built JSON left (A): does not check once rewritten: "),
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("recheck.in.lsc"));
}

#[test]
fn a_file_without_the_json_import_is_left_with_a_note() {
    let (dir, file) = copy("noimport");
    let out = lsc(&dir, &["fix", "--hand-json", &file], &[]);
    let said = stderr(&out);
    assert!(out.status.success(), "{said}");
    assert_eq!(
        notes(&said),
        [
            "noimport.lsc:5: note: hand-built JSON left (A): its file does not import lsc/json: add `import lsc/json`, then run the rule again"
        ]
    );
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("noimport.in.lsc"));
}

#[test]
fn prove_catches_a_wrong_rewrite_and_writes_nothing() {
    let (dir, file) = copy("shapes");
    let out = lsc(&dir, &["fix", "--hand-json", "--prove", &file], &[("LSC_HAND_JSON_PROVE", "skew")]);
    let said = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("lsc fix --hand-json --prove: shapes.lsc: 21 sites, 828 cases, 828 differences\n"),
        "{said}"
    );
    assert!(said.contains("site 0 differs") || said.contains("the proof folder is kept"), "{said}");
    assert!(
        said.contains("shapes.lsc:19: note: hand-built JSON left (A): `--prove` did not pass for its file"),
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("shapes.in.lsc"));
}

#[test]
fn prove_goes_with_hand_json_alone() {
    let (dir, file) = copy("shapes");
    let alone = lsc(&dir, &["fix", "--prove", &file], &[]);
    assert_eq!(alone.status.code(), Some(1), "{}", stderr(&alone));
    assert!(stderr(&alone).contains("`--prove` proves the rewrites of `--hand-json`"), "{}", stderr(&alone));
    let mixed = lsc(&dir, &["fix", "--hand-json", "--fluent", &file], &[]);
    assert_eq!(mixed.status.code(), Some(1), "{}", stderr(&mixed));
    assert!(
        stderr(&mixed).contains("`--hand-json` makes only the rewrite of hand-built JSON"),
        "{}",
        stderr(&mixed)
    );
    let changed = lsc(&dir, &["fix", "--hand-json", "--exit-changed", &file], &[]);
    assert_eq!(changed.status.code(), Some(1), "{}", stderr(&changed));
    assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), fixture("shapes.in.lsc"));
}
